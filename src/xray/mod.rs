//! Starting and supervising the xray process.

pub mod api;
pub mod config;

use crate::util::{now, Result};
use crate::{bail, log};
use serde_json::Value;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, RwLock};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};

const LOG_LINES: usize = 600;

struct Running {
    pid: u32,
    kill_tx: oneshot::Sender<()>,
    done_rx: oneshot::Receiver<()>,
}

#[derive(Clone, Default, serde::Serialize)]
pub struct Status {
    pub running: bool,
    pub pid: u32,
    pub started_at: i64,
    pub error: String,
    pub restarts: u64,
}

pub struct Xray {
    pub bin: PathBuf,
    pub asset_dir: Option<PathBuf>,
    pub config_path: PathBuf,
    pub api_port: u16,
    pub api: api::XrayApi,
    pub version: String,
    logs: std::sync::Arc<Mutex<VecDeque<String>>>,
    running: tokio::sync::Mutex<Option<Running>>,
    status: std::sync::Arc<RwLock<Status>>,
    exit_tx: mpsc::UnboundedSender<()>,
}

/// Find the xray binary and the directory with geoip.dat/geosite.dat.
pub fn locate(explicit: Option<&str>) -> Option<(PathBuf, Option<PathBuf>)> {
    let mut cands: Vec<PathBuf> = vec![];
    if let Some(e) = explicit.filter(|s| !s.is_empty()) {
        cands.push(e.into());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.push(d.join("xray/xray"));
            cands.push(d.join("xray"));
        }
    }
    cands.push("/opt/cathode/xray/xray".into());
    cands.push("/usr/local/bin/xray".into());
    cands.push("/usr/bin/xray".into());
    let bin = cands.into_iter().find(|p| p.is_file())?;
    let dir = bin.parent().map(Path::to_path_buf);
    let assets = [dir.clone(), Some("/usr/local/share/xray".into()), Some("/usr/share/xray".into())]
        .into_iter()
        .flatten()
        .find(|d| d.join("geoip.dat").is_file());
    Some((bin, assets))
}

impl Xray {
    pub fn new(
        bin: PathBuf,
        asset_dir: Option<PathBuf>,
        data_dir: &Path,
        api_port: u16,
    ) -> Result<(Xray, mpsc::UnboundedReceiver<()>)> {
        let version = std::process::Command::new(&bin)
            .arg("version")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| s.split_whitespace().nth(1).map(str::to_string))
            .unwrap_or_else(|| "?".into());
        let (exit_tx, exit_rx) = mpsc::unbounded_channel();
        Ok((
            Xray {
                bin,
                asset_dir,
                config_path: data_dir.join("xray.json"),
                api_port,
                api: api::XrayApi::new(api_port)?,
                version,
                logs: Default::default(),
                running: Default::default(),
                status: Default::default(),
                exit_tx,
            },
            exit_rx,
        ))
    }

    fn cmd(&self) -> Command {
        let mut c = Command::new(&self.bin);
        if let Some(a) = &self.asset_dir {
            c.env("XRAY_LOCATION_ASSET", a);
        }
        c.stdin(Stdio::null());
        c
    }

    pub fn status(&self) -> Status {
        let mut s = self.status.read().unwrap().clone();
        if !s.running {
            s.pid = 0;
        }
        s
    }

    pub fn logs(&self, n: usize) -> Vec<String> {
        let l = self.logs.lock().unwrap();
        l.iter().skip(l.len().saturating_sub(n)).cloned().collect()
    }

    fn push_log(logs: &Mutex<VecDeque<String>>, line: String) {
        let mut l = logs.lock().unwrap();
        if l.len() >= LOG_LINES {
            l.pop_front();
        }
        l.push_back(line);
    }

    /// Validate a config with the stock `xray run -test`.
    pub async fn test_config(&self, cfg: &Value) -> Result<()> {
        let path = self.config_path.with_extension("test.json");
        tokio::fs::write(&path, serde_json::to_vec_pretty(cfg)?).await?;
        let out = self
            .cmd()
            .arg("run")
            .arg("-test")
            .arg("-c")
            .arg(&path)
            .output()
            .await?;
        let _ = tokio::fs::remove_file(&path).await;
        if out.status.success() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        // the reason is the last "> ..." part of "Failed to start: ...", warnings are noise
        if let Some(i) = text.find("Failed to start:") {
            let reason = text[i..].lines().next().unwrap_or("");
            let short = reason.rsplit(" > ").next().unwrap_or(reason).trim();
            let short = short.strip_prefix("infra/conf: ").unwrap_or(short);
            let ctx = reason.split(" > ").find(|p| p.contains("with tag")).map(|p| p.trim()).unwrap_or("");
            bail!("xray rejected the config: {short}{}", if ctx.is_empty() { String::new() } else { format!(" ({ctx})") })
        }
        let msg: Vec<&str> = text
            .lines()
            .filter(|l| {
                !l.contains("Reading config") && !l.starts_with("Xray ") && !l.contains("unified platform") && !l.contains("[Warning]")
            })
            .collect();
        bail!("xray rejected the config: {}", msg.join(" ").trim())
    }

    /// Validate the config, write it and (re)start xray.
    pub async fn start(&self, cfg: &Value) -> Result<()> {
        self.test_config(cfg).await?;
        let tmp = self.config_path.with_extension("json.tmp");
        tokio::fs::write(&tmp, serde_json::to_vec_pretty(cfg)?).await?;
        set_private(&tmp);
        tokio::fs::rename(&tmp, &self.config_path).await?;

        let mut guard = self.running.lock().await;
        if let Some(r) = guard.take() {
            Self::kill(r).await;
        }
        let mut child = self
            .cmd()
            .arg("run")
            .arg("-c")
            .arg(&self.config_path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("failed to start {}: {e}", self.bin.display()))?;
        let pid = child.id().unwrap_or(0);
        if let Some(o) = child.stdout.take() {
            tokio::spawn(Self::read_lines(o, self.logs.clone()));
        }
        if let Some(e) = child.stderr.take() {
            tokio::spawn(Self::read_lines(e, self.logs.clone()));
        }
        let (kill_tx, mut kill_rx) = oneshot::channel::<()>();
        let (done_tx, done_rx) = oneshot::channel::<()>();
        let status = self.status.clone();
        let exit_tx = self.exit_tx.clone();
        let logs = self.logs.clone();
        {
            let mut s = status.write().unwrap();
            s.running = true;
            s.pid = pid;
            s.started_at = now();
            s.error.clear();
            s.restarts += 1;
        }
        tokio::spawn(async move {
            tokio::select! {
                st = child.wait() => {
                    let msg = format!("xray exited: {}", st.map(|s| s.to_string()).unwrap_or_else(|e| e.to_string()));
                    log!("{msg}");
                    Self::push_log(&logs, format!("[cathode] {msg}"));
                    {
                        let mut s = status.write().unwrap();
                        s.running = false;
                        s.error = msg;
                    }
                    let _ = exit_tx.send(());
                    // wait until the next start kills us, so `done` is not lost
                    let _ = kill_rx.await;
                }
                _ = &mut kill_rx => {
                    unsafe { libc::kill(pid as i32, libc::SIGTERM); }
                    if tokio::time::timeout(Duration::from_secs(3), child.wait()).await.is_err() {
                        let _ = child.start_kill();
                        let _ = child.wait().await;
                    }
                    status.write().unwrap().running = false;
                }
            }
            let _ = done_tx.send(());
        });
        *guard = Some(Running { pid, kill_tx, done_rx });
        drop(guard);

        // If xray died right away (e.g. the port is taken), report it.
        for _ in 0..8 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if !self.status.read().unwrap().running {
                let tail = self.logs(6).join("\n");
                bail!("xray failed to start:\n{tail}");
            }
        }
        log!("xray started (pid {pid})");
        Ok(())
    }

    async fn kill(r: Running) {
        let _ = r.kill_tx.send(());
        let _ = tokio::time::timeout(Duration::from_secs(5), r.done_rx).await;
        let _ = r.pid;
    }

    pub async fn stop(&self) {
        if let Some(r) = self.running.lock().await.take() {
            Self::kill(r).await;
            log!("xray stopped");
        }
    }

    async fn read_lines<R: AsyncRead + Unpin>(r: R, logs: std::sync::Arc<Mutex<VecDeque<String>>>) {
        let mut lines = BufReader::new(r).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            Self::push_log(&logs, line);
        }
    }
}

pub fn set_private(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600));
}
