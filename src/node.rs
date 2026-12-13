//! Node agent (`cathode node`): runs xray on another server under the panel's control.
//!
//! The panel talks to the node over HTTPS with a bearer token; the node's self-signed
//! certificate is pinned by its SHA-256 on the panel side. xray's gRPC API never leaves
//! 127.0.0.1. The node keeps the last config it got, so it keeps serving users while the
//! panel is unreachable or restarting.

use crate::util::{now, rand_str, Error, Result};
use crate::xray::api::Account;
use crate::xray::Xray;
use crate::{log, setup, sys};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const KEY_PREFIX: &str = "cathode-node:";

/// Node identity, stored in `node.json`.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct NodeConf {
    pub host: String,
    pub port: u16,
    pub token: String,
}

/// What the panel needs to connect: address, token and certificate fingerprint.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Key {
    #[serde(rename = "h")]
    pub host: String,
    #[serde(rename = "p")]
    pub port: u16,
    #[serde(rename = "t")]
    pub token: String,
    #[serde(rename = "f")]
    pub pin: String,
}

impl Key {
    pub fn encode(&self) -> String {
        format!("{KEY_PREFIX}{}", crate::util::b64url(serde_json::to_string(self).unwrap().as_bytes()))
    }
    pub fn decode(s: &str) -> Result<Key> {
        let body = s.trim().strip_prefix(KEY_PREFIX).ok_or("this is not a node key (it starts with cathode-node:)")?;
        let raw = crate::linkparse::b64_any(body).ok_or("the node key is damaged")?;
        let k: Key = serde_json::from_slice(&raw).map_err(|_| Error("the node key is damaged".into()))?;
        if k.host.is_empty() || k.port == 0 || k.token.len() < 16 || k.pin.len() != 64 {
            return Err("the node key is incomplete".into());
        }
        Ok(k)
    }
}

fn pem_to_der(pem: &str) -> Option<Vec<u8>> {
    let b64: String = pem.lines().filter(|l| !l.starts_with("-----")).collect();
    crate::linkparse::b64_any(&b64)
}

/// Loads (or creates on first run) the node identity and its certificate.
pub fn load_or_init(dir: &Path, host: Option<&str>, port: Option<u16>) -> Result<(NodeConf, String)> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("node.json");
    let mut conf: NodeConf = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut changed = false;
    if conf.token.is_empty() {
        conf.token = rand_str(40);
        changed = true;
    }
    if let Some(h) = host.filter(|h| !h.is_empty()) {
        if conf.host != h {
            conf.host = h.to_string();
            changed = true;
        }
    }
    if let Some(p) = port.filter(|p| *p > 0) {
        if conf.port != p {
            conf.port = p;
            changed = true;
        }
    }
    if conf.port == 0 {
        conf.port = 20000 + (rand::random::<u16>() % 40000);
        changed = true;
    }
    if changed {
        std::fs::write(&path, serde_json::to_vec_pretty(&conf)?)?;
        crate::xray::set_private(&path);
    }
    let (crt, key) = (dir.join("node.crt"), dir.join("node.key"));
    if !crt.is_file() || !key.is_file() {
        let (c, k) = setup::self_signed(&conf.host)?;
        std::fs::write(&crt, c)?;
        std::fs::write(&key, k)?;
        crate::xray::set_private(&key);
    }
    let der = pem_to_der(&std::fs::read_to_string(&crt)?).ok_or("cannot read node.crt")?;
    Ok((conf, crate::http::cert_sha256(&der)))
}

pub fn key_of(conf: &NodeConf, pin: &str) -> Key {
    Key { host: conf.host.clone(), port: conf.port, token: conf.token.clone(), pin: pin.to_string() }
}

struct Node {
    xray: Xray,
    dir: PathBuf,
    token: String,
    /// the config last received from the panel (without the node-local api port) and its hash
    cur: tokio::sync::Mutex<Option<(Value, String)>>,
    hash: Mutex<String>,
    sys: Mutex<sys::Sampler>,
    started: i64,
    fails: Mutex<(u32, i64)>,
}

pub fn config_hash(cfg: &Value) -> String {
    // serde_json keeps object keys sorted, so the same config always hashes the same
    Sha256::digest(serde_json::to_vec(cfg).unwrap_or_default()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Config with every inbound's client list removed: if two configs are equal this way,
/// the difference can be applied through the API without restarting xray.
fn without_clients(cfg: &Value) -> Value {
    let mut c = cfg.clone();
    if let Some(ins) = c["inbounds"].as_array_mut() {
        for i in ins {
            if let Some(s) = i["settings"].as_object_mut() {
                s.remove("clients");
            }
        }
    }
    c
}

fn clients_by_email(ib: &Value) -> HashMap<String, Value> {
    ib["settings"]["clients"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["email"].as_str().map(|e| (e.to_string(), c.clone())))
        .collect()
}

fn account<'a>(ib: &'a Value, c: &'a Value) -> Option<Account<'a>> {
    let s = |v: &'a Value| v.as_str().unwrap_or("");
    match s(&ib["protocol"]) {
        "vless" => Some(Account::Vless { id: s(&c["id"]), flow: s(&c["flow"]) }),
        "vmess" => Some(Account::Vmess { id: s(&c["id"]) }),
        "trojan" => Some(Account::Trojan { password: s(&c["password"]) }),
        "shadowsocks" => {
            let m = s(&ib["settings"]["method"]);
            if m.starts_with("2022-") {
                Some(Account::Shadowsocks2022 { key: s(&c["password"]) })
            } else {
                let cm = s(&c["method"]);
                Some(Account::Shadowsocks { password: s(&c["password"]), method: if cm.is_empty() { m } else { cm } })
            }
        }
        _ => None,
    }
}

impl Node {
    fn run_cfg(&self, cfg: &Value) -> Value {
        let mut c = cfg.clone();
        c["api"]["listen"] = format!("127.0.0.1:{}", self.xray.api_port).into();
        c
    }

    /// Applies a config from the panel. Returns (restarted, hot changes).
    async fn apply(&self, cfg: Value) -> Result<(bool, usize)> {
        if !cfg["inbounds"].is_array() || !cfg["outbounds"].is_array() {
            return Err("not an xray config".into());
        }
        let hash = config_hash(&cfg);
        let mut cur = self.cur.lock().await;
        let running = self.xray.status().running;
        if running && cur.as_ref().map(|c| c.1 == hash).unwrap_or(false) {
            return Ok((false, 0));
        }
        if let (true, Some((old, _))) = (running, cur.as_ref()) {
            if without_clients(old) == without_clients(&cfg) {
                match self.hot_diff(old, &cfg).await {
                    Ok(n) => {
                        self.save(&cfg, &hash);
                        *cur = Some((cfg, hash.clone()));
                        *self.hash.lock().unwrap() = hash;
                        return Ok((false, n));
                    }
                    Err(e) => log!("hot update failed ({e}), restarting xray"),
                }
            }
        }
        self.xray.start(&self.run_cfg(&cfg)).await?;
        self.save(&cfg, &hash);
        *cur = Some((cfg, hash.clone()));
        *self.hash.lock().unwrap() = hash;
        Ok((true, 0))
    }

    async fn hot_diff(&self, old: &Value, new: &Value) -> Result<usize> {
        let api = &self.xray.api;
        let mut n = 0;
        let empty = vec![];
        let olds: HashMap<&str, &Value> = old["inbounds"]
            .as_array()
            .unwrap_or(&empty)
            .iter()
            .filter_map(|i| i["tag"].as_str().map(|t| (t, i)))
            .collect();
        for ib in new["inbounds"].as_array().unwrap_or(&empty) {
            let Some(tag) = ib["tag"].as_str() else { continue };
            let Some(oib) = olds.get(tag) else { continue };
            let (oc, nc) = (clients_by_email(oib), clients_by_email(ib));
            for (email, c) in &oc {
                if nc.get(email) != Some(c) {
                    api.remove_user(tag, email).await?;
                    n += 1;
                }
            }
            for (email, c) in &nc {
                if oc.get(email) != Some(c) {
                    let acc = account(ib, c).ok_or("unsupported protocol")?;
                    api.add_user(tag, email, &acc).await?;
                    n += 1;
                }
            }
        }
        if n > 0 {
            log!("{n} user changes applied without restarting xray");
        }
        Ok(n)
    }

    fn save(&self, cfg: &Value, hash: &str) {
        let p = self.dir.join("node-config.json");
        if std::fs::write(&p, serde_json::to_vec(cfg).unwrap_or_default()).is_ok() {
            crate::xray::set_private(&p);
        }
        let _ = hash;
    }

    fn authorized(&self, h: &HeaderMap) -> bool {
        let got = h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
        // constant-time comparison
        let (a, b) = (got.as_bytes(), self.token.as_bytes());
        a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }
}

type St = State<Arc<Node>>;

fn err(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({"error": msg.into()}))).into_response()
}

async fn guard(n: &Node, h: &HeaderMap) -> std::result::Result<(), Response> {
    if n.authorized(h) {
        return Ok(());
    }
    let delay = {
        let mut f = n.fails.lock().unwrap();
        if now() - f.1 > 600 {
            *f = (0, now());
        }
        f.0 += 1;
        (f.0.min(20) as u64) * 200
    };
    tokio::time::sleep(Duration::from_millis(delay)).await;
    Err(err(StatusCode::UNAUTHORIZED, "bad token"))
}

fn state_json(n: &Node) -> Value {
    let st = n.xray.status();
    let sys = n.sys.lock().unwrap().sample();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "xray_version": n.xray.version,
        "running": st.running,
        "config_hash": *n.hash.lock().unwrap(),
        "uptime": now() - n.started,
        "sys": sys,
    })
}

async fn h_state(State(n): St, h: HeaderMap) -> Response {
    if let Err(r) = guard(&n, &h).await {
        return r;
    }
    Json(state_json(&n)).into_response()
}

async fn h_config(State(n): St, h: HeaderMap, Json(cfg): Json<Value>) -> Response {
    if let Err(r) = guard(&n, &h).await {
        return r;
    }
    match n.apply(cfg).await {
        Ok((restarted, changes)) => Json(json!({"ok": true, "restarted": restarted, "changes": changes})).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e.0),
    }
}

/// Traffic deltas since the last call + online users + node state, in one round trip.
async fn h_stats(State(n): St, h: HeaderMap) -> Response {
    if let Err(r) = guard(&n, &h).await {
        return r;
    }
    let mut stats: Vec<(String, i64)> = vec![];
    let mut online: HashMap<String, Vec<String>> = HashMap::new();
    if n.xray.status().running {
        if let Ok(v) = n.xray.api.query_stats(true).await {
            stats = v.into_iter().filter(|s| s.value != 0).map(|s| (s.name, s.value)).collect();
        }
        if let Ok(list) = n.xray.api.online_users().await {
            online = list.into_iter().map(|u| (u.email, u.ips.into_iter().map(|i| i.ip).collect())).collect();
        }
    }
    let mut v = state_json(&n);
    v["stats"] = json!(stats);
    v["online"] = json!(online);
    Json(v).into_response()
}

async fn h_ports(State(n): St, h: HeaderMap) -> Response {
    if let Err(r) = guard(&n, &h).await {
        return r;
    }
    let mut v: Vec<u16> = sys::busy_ports().into_iter().collect();
    v.sort();
    Json(v).into_response()
}

#[derive(Deserialize)]
struct SniQ {
    #[serde(default)]
    domains: String,
}

async fn h_sni(State(n): St, h: HeaderMap, Query(q): Query<SniQ>) -> Response {
    if let Err(r) = guard(&n, &h).await {
        return r;
    }
    if q.domains.trim().is_empty() {
        return Json(json!({"best": setup::best_sni().await})).into_response();
    }
    let d: Vec<String> = q.domains.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).take(30).collect();
    Json(setup::sni_scan(&d).await).into_response()
}

/// `cathode node`: the agent's main loop.
pub async fn run(dir: PathBuf, host: Option<String>, port: Option<u16>, xray_bin: Option<String>) -> Result<()> {
    let host = match host {
        Some(h) => Some(h),
        None if !dir.join("node.json").is_file() => setup::public_ip().await,
        None => None,
    };
    let (conf, pin) = load_or_init(&dir, host.as_deref(), port)?;
    let (bin, assets) = crate::xray::locate(xray_bin.as_deref()).ok_or("xray not found: install it or pass --xray PATH")?;
    let api_port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let (x, mut exit_rx) = Xray::new(bin, assets, &dir, api_port)?;
    log!("Cathode node {} | xray {} ({})", env!("CARGO_PKG_VERSION"), x.version, x.bin.display());
    let node = Arc::new(Node {
        xray: x,
        dir: dir.clone(),
        token: conf.token.clone(),
        cur: Default::default(),
        hash: Default::default(),
        sys: Mutex::new(sys::Sampler::new()),
        started: now(),
        fails: Default::default(),
    });
    // serve users with the last known config right away, even before the panel calls in
    if let Some(cfg) = std::fs::read(dir.join("node-config.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
        match node.apply(cfg).await {
            Ok(_) => log!("xray started with the last config from the panel"),
            Err(e) => log!("saved config rejected: {e}"),
        }
    } else {
        log!("waiting for the panel to send a config");
    }
    // restart xray if it crashes
    let n2 = node.clone();
    tokio::spawn(async move {
        let mut backoff = 1u64;
        while exit_rx.recv().await.is_some() {
            tokio::time::sleep(Duration::from_secs(backoff)).await;
            backoff = (backoff * 2).min(60);
            if n2.xray.status().running {
                continue;
            }
            let cfg = n2.cur.lock().await.as_ref().map(|c| n2.run_cfg(&c.0));
            if let Some(cfg) = cfg {
                log!("restarting xray after a crash");
                match n2.xray.start(&cfg).await {
                    Ok(()) => backoff = 1,
                    Err(e) => log!("failed to restart xray: {e}"),
                }
            }
        }
    });

    let app = Router::new()
        .route("/v1/state", get(h_state))
        .route("/v1/config", put(h_config))
        .route("/v1/stats", post(h_stats))
        .route("/v1/ports", get(h_ports))
        .route("/v1/sni", get(h_sni))
        .layer(axum::extract::DefaultBodyLimit::max(64 << 20))
        .with_state(node.clone());
    let tls = axum_server::tls_rustls::RustlsConfig::from_pem_file(dir.join("node.crt"), dir.join("node.key"))
        .await
        .map_err(|e| Error(format!("node certificate: {e}")))?;
    let addr = SocketAddr::from(([0, 0, 0, 0], conf.port));
    let handle = axum_server::Handle::new();
    let srv = axum_server::bind(addr)
        .acceptor(axum_server::tls_rustls::RustlsAcceptor::new(tls).acceptor(crate::web::NoDelay))
        .handle(handle.clone());
    log!("node API: https://{}:{} (listening on {addr})", crate::app::host_for_url(&conf.host), conf.port);
    log!("connection key (paste it into the panel → Nodes): run `cathode node-key` to print it");
    let _ = pin;
    let task = tokio::spawn(async move { srv.serve(app.into_make_service()).await });

    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
        r = task => log!("node API stopped: {r:?}"),
    }
    log!("shutting down…");
    handle.shutdown();
    node.xray.stop().await;
    Ok(())
}
