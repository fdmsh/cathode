//! Shared panel state: settings, user sync with xray, stats collection.

use crate::db::{Db, Inbound, User};
use crate::sys::Sampler;
use crate::util::{now, Result};
use crate::xray::config::{self, cred_fingerprint, LiveMap};
use crate::xray::Xray;
use crate::log;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::Arc;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::Duration;
use tokio::sync::Notify;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Settings {
    pub panel_listen: String,
    pub panel_port: u16,
    pub panel_path: String,
    /// self | custom | off
    pub panel_tls: String,
    pub tls_cert: String,
    pub tls_key: String,
    pub admin_user: String,
    /// Server address used in links (IP or domain)
    pub server_host: String,
    pub sub_path: String,
    /// Public subscription base URL, e.g. https://sub.example.com — if empty, http(s)://server_host:panel_port
    pub sub_base_url: String,
    pub sub_title: String,
    pub sub_update_hours: i64,
    pub sub_support_url: String,
    pub stats_interval: i64,
    pub block_private: bool,
    pub block_torrent: bool,
    pub xray_loglevel: String,
    pub xray_bin: String,
    pub custom_outbounds: String,
    pub custom_rules: String,
    /// routing templates
    pub rt_block_ads: bool,
    pub rt_block_quic: bool,
    /// Russian sites: off | direct | block
    pub rt_ru: String,
    /// exit (upstream) mode: off | all | except_ru | services
    pub rt_exit: String,
    pub rt_exit_services: Vec<String>,
    /// DNS: off | doh
    pub rt_dns: String,
    /// exit servers pasted as links, one per line
    pub exit_links: String,
    /// Telegram admin bot (the token is never sent back to the browser)
    pub tg_token: String,
    /// numeric Telegram user IDs allowed to use the bot, comma-separated
    pub tg_admins: String,
    pub tg_lang: String,
    pub tg_api: String,
    /// reach api.telegram.org through the exit server (for servers where Telegram is blocked)
    pub tg_via_exit: bool,
    pub tg_notify_down: bool,
    pub tg_notify_users: bool,
    pub tg_notify_logins: bool,
    pub tg_report: bool,
    /// UTC hour of the daily report
    pub tg_report_hour: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            panel_listen: "0.0.0.0".into(),
            panel_port: 2053,
            panel_path: "/panel/".into(),
            panel_tls: "self".into(),
            tls_cert: String::new(),
            tls_key: String::new(),
            admin_user: "admin".into(),
            server_host: String::new(),
            sub_path: "/sub/".into(),
            sub_base_url: String::new(),
            sub_title: "Cathode VPN".into(),
            sub_update_hours: 12,
            sub_support_url: String::new(),
            stats_interval: 10,
            block_private: true,
            block_torrent: false,
            xray_loglevel: "warning".into(),
            xray_bin: String::new(),
            custom_outbounds: String::new(),
            custom_rules: String::new(),
            rt_block_ads: false,
            rt_block_quic: false,
            rt_ru: "off".into(),
            rt_exit: "off".into(),
            rt_exit_services: vec!["ai".into()],
            rt_dns: "off".into(),
            exit_links: String::new(),
            tg_token: String::new(),
            tg_admins: String::new(),
            tg_lang: "en".into(),
            tg_api: "https://api.telegram.org".into(),
            tg_via_exit: false,
            tg_notify_down: true,
            tg_notify_users: true,
            tg_notify_logins: true,
            tg_report: true,
            tg_report_hour: 6,
        }
    }
}

impl Settings {
    pub fn load(db: &Db) -> Settings {
        let kv = db.settings();
        let mut obj = serde_json::Map::new();
        let defaults = serde_json::to_value(Settings::default()).unwrap();
        for (k, def) in defaults.as_object().unwrap() {
            let v = match kv.get(k) {
                Some(s) => match def {
                    Value::String(_) => Value::String(s.clone()),
                    _ => serde_json::from_str(s).unwrap_or(def.clone()),
                },
                None => def.clone(),
            };
            obj.insert(k.clone(), v);
        }
        serde_json::from_value(Value::Object(obj)).unwrap_or_default()
    }

    pub fn save(&self, db: &Db) -> Result<()> {
        let v = serde_json::to_value(self)?;
        for (k, val) in v.as_object().unwrap() {
            let s = match val {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            db.set(k, &s)?;
        }
        Ok(())
    }

    pub fn normalize(&mut self) {
        fn norm(p: &str) -> String {
            let t = p.trim().trim_matches('/');
            if t.is_empty() {
                "/".into()
            } else {
                format!("/{t}/")
            }
        }
        self.panel_path = norm(&self.panel_path);
        self.sub_path = norm(&self.sub_path);
        if self.sub_path == "/" {
            self.sub_path = "/sub/".into();
        }
        self.sub_base_url = self.sub_base_url.trim().trim_end_matches('/').to_string();
        self.server_host = self.server_host.trim().to_string();
        self.stats_interval = self.stats_interval.clamp(2, 300);
        self.sub_update_hours = self.sub_update_hours.clamp(1, 168);
        let pick = |v: &str, ok: &[&str]| if ok.contains(&v) { v.to_string() } else { ok[0].to_string() };
        self.rt_ru = pick(&self.rt_ru, &["off", "direct", "block"]);
        self.rt_exit = pick(&self.rt_exit, &["off", "all", "except_ru", "services"]);
        self.rt_dns = pick(&self.rt_dns, &["off", "doh"]);
        self.rt_exit_services.retain(|k| crate::routing::SERVICES.iter().any(|(x, ..)| x == k));
        self.rt_exit_services.dedup();
        self.tg_token = self.tg_token.trim().to_string();
        self.tg_admins = self
            .tg_admins
            .split([',', ' ', ';', '\n'])
            .filter(|x| !x.is_empty() && x.parse::<i64>().is_ok())
            .collect::<Vec<_>>()
            .join(", ");
        self.tg_lang = pick(&self.tg_lang, &["en", "ru"]);
        self.tg_api = self.tg_api.trim().trim_end_matches('/').to_string();
        if !(self.tg_api.starts_with("https://") || self.tg_api.starts_with("http://")) {
            self.tg_api = "https://api.telegram.org".into();
        }
        self.tg_report_hour = self.tg_report_hour.clamp(0, 23);
    }

    pub fn tg_admin_ids(&self) -> Vec<i64> {
        self.tg_admins.split([',', ' ']).filter_map(|x| x.trim().parse().ok()).collect()
    }

    pub fn tls_on(&self) -> bool {
        self.panel_tls != "off"
    }

    /// Public subscription URL of a user.
    pub fn sub_url(&self, token: &str) -> String {
        let base = if !self.sub_base_url.is_empty() {
            self.sub_base_url.clone()
        } else {
            let scheme = if self.tls_on() { "https" } else { "http" };
            format!("{scheme}://{}:{}", host_for_url(&self.server_host), self.panel_port)
        };
        format!("{base}{}{token}", self.sub_path)
    }

    pub fn panel_url(&self) -> String {
        let scheme = if self.tls_on() { "https" } else { "http" };
        format!("{scheme}://{}:{}{}", host_for_url(&self.server_host), self.panel_port, self.panel_path)
    }
}

pub fn host_for_url(h: &str) -> String {
    if h.contains(':') && !h.starts_with('[') {
        format!("[{h}]")
    } else {
        h.to_string()
    }
}

pub struct App {
    pub db: Db,
    pub data_dir: PathBuf,
    pub xray: Xray,
    pub settings: RwLock<Settings>,
    /// Users currently loaded into xray. The same mutex serializes all xray changes.
    pub live: tokio::sync::Mutex<LiveMap>,
    /// Online users: name -> IP addresses
    pub online: RwLock<HashMap<String, Vec<String>>>,
    pub sys: Mutex<Sampler>,
    pub login_fails: Mutex<HashMap<IpAddr, (u32, i64)>>,
    pub started_at: i64,
    /// Proxied traffic speed, bytes/s
    pub speed_up: AtomicI64,
    pub speed_down: AtomicI64,
    pub last_collect: AtomicI64,
    /// Web server restart signal (port/path/TLS change)
    pub web_restart: Notify,
    /// Exit servers xray refused to load
    pub rejected_exits: Mutex<crate::routing::Rejected>,
    /// Third-party links for user subscriptions, cached per ext_subs generation
    pub ext_links_cache: Mutex<(u64, Arc<Vec<(String, String)>>)>,
    pub node_state: RwLock<HashMap<i64, crate::nodes::NodeState>>,
    node_locks: Mutex<HashMap<i64, Arc<tokio::sync::Mutex<()>>>>,
    /// wakes the node supervisor after any change
    pub nodes_notify: Notify,
    /// events for the Telegram bot (failed logins, …)
    tg_tx: tokio::sync::mpsc::UnboundedSender<String>,
    pub tg_rx: Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<String>>>,
    /// local port of the tunnel to api.telegram.org through the exit server
    pub tg_port: u16,
}

impl App {
    pub fn new(db: Db, data_dir: PathBuf, xray: Xray) -> App {
        let settings = Settings::load(&db);
        let (tg_tx, tg_rx) = tokio::sync::mpsc::unbounded_channel();
        let tg_port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map(|a| a.port()).unwrap_or(0);
        App {
            db,
            data_dir,
            xray,
            settings: RwLock::new(settings),
            live: Default::default(),
            online: Default::default(),
            sys: Mutex::new(Sampler::new()),
            login_fails: Default::default(),
            started_at: now(),
            speed_up: AtomicI64::new(0),
            speed_down: AtomicI64::new(0),
            last_collect: AtomicI64::new(now()),
            web_restart: Notify::new(),
            rejected_exits: Default::default(),
            ext_links_cache: Mutex::new((u64::MAX, Arc::new(vec![]))),
            node_state: Default::default(),
            node_locks: Default::default(),
            nodes_notify: Notify::new(),
            tg_tx,
            tg_rx: Mutex::new(Some(tg_rx)),
            tg_port,
        }
    }

    /// Sends an event to the Telegram bot (ignored when the bot is off).
    pub fn notify(&self, text: String) {
        let _ = self.tg_tx.send(text);
    }

    /// Is the Telegram tunnel through the exit server part of the config?
    pub fn tg_tunnel(&self, s: &Settings, exits: usize) -> bool {
        s.tg_via_exit && exits > 0 && self.tg_port > 0
    }

    /// Client-link address of every enabled node.
    pub fn node_hosts(&self) -> HashMap<i64, String> {
        self.db.nodes().unwrap_or_default().into_iter().filter(|n| n.enabled).map(|n| (n.id, n.host)).collect()
    }

    pub fn node_lock(&self, id: i64) -> Arc<tokio::sync::Mutex<()>> {
        self.node_locks.lock().unwrap().entry(id).or_default().clone()
    }

    /// Config for a node: its inbounds and their users, the shared blocking/DNS rules.
    /// Exits and custom JSON stay on this server (a node usually is the exit itself).
    pub fn build_node_config(&self, node_id: i64) -> Result<Value> {
        let inbounds: Vec<Inbound> = self.db.inbounds()?.into_iter().filter(|i| i.node_id == node_id).collect();
        let users = self.db.active_users_with_inbounds(now())?;
        let mut s = self.settings();
        s.rt_exit = "off".into();
        let o = config::Opts {
            api_port: 0, // the node puts its own port here
            loglevel: &s.xray_loglevel,
            custom_outbounds: Value::Null,
            custom_rules: Value::Null,
            plan: crate::routing::plan(&s, &[], 0),
        };
        Ok(config::build(&inbounds, &users, &o).0)
    }

    /// Online users on this server and all nodes: name -> IPs.
    pub fn online_all(&self) -> HashMap<String, Vec<String>> {
        let mut m = self.online.read().unwrap().clone();
        for st in self.node_state.read().unwrap().values() {
            for (k, v) in &st.online {
                m.entry(k.clone()).or_default().extend(v.iter().cloned());
            }
        }
        m
    }

    pub fn exits(&self, s: &Settings) -> Vec<crate::routing::Exit> {
        let rej = self.rejected_exits.lock().unwrap().clone();
        crate::routing::exits(&self.db, s, &rej)
    }

    /// Links from third-party subscriptions marked "add to my users' subscriptions":
    /// (name, link). Broken links of a known type are dropped, unknown types pass through.
    pub fn ext_user_links(&self) -> Arc<Vec<(String, String)>> {
        let gen = self.db.ext_gen();
        let mut c = self.ext_links_cache.lock().unwrap();
        if c.0 != gen {
            let mut v = vec![];
            for e in self.db.ext_subs().unwrap_or_default() {
                if e.enabled && e.in_user_subs {
                    for l in e.link_list() {
                        let name = match crate::linkparse::parse(l) {
                            Ok(x) => x.name,
                            Err(_) if crate::linkparse::is_known(l) => continue,
                            Err(_) => String::new(),
                        };
                        v.push((if name.is_empty() { e.name.clone() } else { name }, l.to_string()));
                    }
                }
            }
            *c = (gen, Arc::new(v));
        }
        c.1.clone()
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    fn opts(&self) -> (Settings, Value, Value) {
        let s = self.settings();
        let parse = |t: &str| -> Value {
            if t.trim().is_empty() {
                Value::Null
            } else {
                serde_json::from_str(t).unwrap_or(Value::Null)
            }
        };
        let o = parse(&s.custom_outbounds);
        let r = parse(&s.custom_rules);
        (s, o, r)
    }

    pub fn build_config(&self) -> Result<(Value, LiveMap)> {
        let exits = self.exits(&self.settings());
        self.build_with(&exits)
    }

    fn build_with(&self, exits: &[crate::routing::Exit]) -> Result<(Value, LiveMap)> {
        let inbounds: Vec<Inbound> = self.db.inbounds()?.into_iter().filter(|i| i.node_id == 0).collect();
        let users = self.db.active_users_with_inbounds(now())?;
        let (s, co, cr) = self.opts();
        let o = config::Opts {
            api_port: self.xray.api_port,
            loglevel: &s.xray_loglevel,
            custom_outbounds: co,
            custom_rules: cr,
            plan: crate::routing::plan(&s, exits, if self.tg_tunnel(&s, exits.len()) { self.tg_port } else { 0 }),
        };
        Ok(config::build(&inbounds, &users, &o))
    }

    /// Full config rebuild and xray restart (inbound or routing changes).
    pub async fn apply_all(&self) -> Result<()> {
        let mut live = self.live.lock().await;
        if let Err(e) = self.collect().await {
            log!("stats before restart: {e}");
        }
        // a server from a third-party subscription that xray can't load must not take the
        // whole config down: leave it out, remember why, and try again
        for _ in 0..8 {
            let exits = self.exits(&self.settings());
            let (cfg, map) = self.build_with(&exits)?;
            match self.xray.start(&cfg).await {
                Ok(()) => {
                    *live = map;
                    let keep: std::collections::HashSet<String> = self.exits_all_keys();
                    self.rejected_exits.lock().unwrap().retain(|k, _| keep.contains(k));
                    self.nodes_notify.notify_one();
                    return Ok(());
                }
                Err(e) => {
                    let bad = e.0.split("with tag exit-").nth(1).and_then(|t| {
                        t.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<usize>().ok()
                    });
                    match bad.and_then(|i| exits.get(i)) {
                        Some(x) => {
                            log!("exit server \"{}\" ({}:{}) left out: {}", x.name, x.host, x.port, e.0);
                            self.rejected_exits.lock().unwrap().insert(x.key.clone(), (x.name.clone(), e.0.clone()));
                        }
                        None => return Err(e),
                    }
                }
            }
        }
        Err("too many exit servers were rejected by xray".into())
    }

    /// Keys of all exit candidates, rejected ones included (to forget stale rejections).
    fn exits_all_keys(&self) -> std::collections::HashSet<String> {
        crate::routing::exits(&self.db, &self.settings(), &Default::default()).into_iter().map(|e| e.key).collect()
    }

    /// Hot user sync through the xray API, without a restart.
    /// Diffs what should be loaded (the database) against what is loaded and applies the difference.
    pub async fn sync(&self) -> Result<()> {
        // nodes catch up on their own (users there change too)
        self.nodes_notify.notify_one();
        let mut live = self.live.lock().await;
        if !self.xray.status().running {
            return Ok(());
        }
        let inbounds: HashMap<i64, Inbound> = self
            .db
            .inbounds()?
            .into_iter()
            .filter(|i| i.enabled && i.node_id == 0)
            .map(|i| (i.id, i))
            .collect();
        let by_tag: HashMap<&str, &Inbound> = inbounds.values().map(|i| (i.tag.as_str(), i)).collect();
        let users = self.db.active_users_with_inbounds(now())?;
        let mut desired: HashMap<i64, (&User, HashSet<String>)> = HashMap::new();
        for (u, ibs) in &users {
            let tags: HashSet<String> =
                ibs.iter().filter_map(|i| inbounds.get(i)).map(|i| i.tag.clone()).collect();
            if !tags.is_empty() {
                desired.insert(u.id, (u, tags));
            }
        }

        let api = &self.xray.api;
        let mut changed = 0usize;
        let res: Result<()> = async {
            // removals
            let ids: Vec<i64> = live.keys().copied().collect();
            for id in ids {
                let lu = live.get(&id).unwrap().clone();
                let (keep, cred_same): (HashSet<String>, bool) = match desired.get(&id) {
                    Some((u, tags)) => (tags.clone(), cred_fingerprint(u) == lu.cred),
                    None => (HashSet::new(), false),
                };
                let mut left = lu.tags.clone();
                for tag in &lu.tags {
                    if !cred_same || !keep.contains(tag) {
                        api.remove_user(tag, &lu.name).await?;
                        left.remove(tag);
                        changed += 1;
                    }
                }
                if left.is_empty() {
                    live.remove(&id);
                } else {
                    live.get_mut(&id).unwrap().tags = left;
                }
            }
            // additions
            for (id, (u, tags)) in &desired {
                let have: HashSet<String> = live.get(id).map(|l| l.tags.clone()).unwrap_or_default();
                for tag in tags.difference(&have) {
                    let ib = by_tag[tag.as_str()];
                    let mut buf = String::new();
                    let acc = config::account(ib, u, &mut buf);
                    api.add_user(tag, &u.name, &acc).await?;
                    changed += 1;
                    let e = live.entry(*id).or_insert_with(|| config::LiveUser {
                        name: u.name.clone(),
                        cred: cred_fingerprint(u),
                        tags: HashSet::new(),
                    });
                    e.tags.insert(tag.clone());
                }
            }
            Ok(())
        }
        .await;
        drop(live);
        if changed > 0 {
            log!("sync: {changed} changes applied without restarting xray");
        }
        if let Err(e) = res {
            log!("xray API unavailable ({e}), reloading the full config");
            self.apply_all().await?;
        }
        Ok(())
    }

    /// Pull traffic deltas from xray and store them in the database.
    pub async fn collect(&self) -> Result<()> {
        if !self.xray.status().running {
            return Ok(());
        }
        let stats = self.xray.api.query_stats(true).await?;
        let (tu, td) = self.ingest_stats(stats.iter().map(|s| (s.name.as_str(), s.value)))?;
        let t = now();
        let dt = (t - self.last_collect.swap(t, Ordering::Relaxed)).max(1);
        self.speed_up.store(tu / dt, Ordering::Relaxed);
        self.speed_down.store(td / dt, Ordering::Relaxed);
        Ok(())
    }

    /// Stores xray traffic counters ("user>>>name>>>traffic>>>uplink" ...), from this
    /// server or a node. Returns the inbound totals (up, down).
    pub fn ingest_stats<'a>(&self, stats: impl Iterator<Item = (&'a str, i64)>) -> Result<(i64, i64)> {
        let mut users: HashMap<&str, (i64, i64)> = HashMap::new();
        let mut inbounds: HashMap<&str, (i64, i64)> = HashMap::new();
        for (name, value) in stats {
            if value == 0 {
                continue;
            }
            let p: Vec<&str> = name.split(">>>").collect();
            if p.len() != 4 || p[2] != "traffic" {
                continue;
            }
            let m = match p[0] {
                "user" => &mut users,
                "inbound" => &mut inbounds,
                _ => continue,
            };
            let e = m.entry(p[1]).or_default();
            if p[3] == "uplink" {
                e.0 += value;
            } else {
                e.1 += value;
            }
        }
        let (tu, td) = inbounds.values().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        if users.is_empty() && inbounds.is_empty() {
            return Ok((0, 0));
        }
        let u: Vec<(String, i64, i64)> = users.into_iter().map(|(k, v)| (k.to_string(), v.0, v.1)).collect();
        let i: Vec<(String, i64, i64)> = inbounds.into_iter().map(|(k, v)| (k.to_string(), v.0, v.1)).collect();
        self.db.add_traffic(&u, &i, now())?;
        Ok((tu, td))
    }

    pub fn is_online(&self, name: &str) -> bool {
        self.online.read().unwrap().contains_key(name)
            || self.node_state.read().unwrap().values().any(|s| s.online.contains_key(name))
    }

    pub fn online_ips(&self, name: &str) -> Vec<String> {
        let mut v = self.online.read().unwrap().get(name).cloned().unwrap_or_default();
        for s in self.node_state.read().unwrap().values() {
            if let Some(ips) = s.online.get(name) {
                v.extend(ips.iter().cloned());
            }
        }
        v
    }

    /// Background loop: stats, online users, limits/expiry, periodic resets.
    pub async fn stats_loop(self: std::sync::Arc<Self>) {
        let mut last_err = String::new();
        loop {
            let iv = self.settings().stats_interval.clamp(2, 300) as u64;
            tokio::time::sleep(Duration::from_secs(iv)).await;
            let mut err = String::new();
            if let Err(e) = self.collect().await {
                err = e.0;
            }
            if self.xray.status().running {
                match self.xray.api.online_users().await {
                    Ok(list) => {
                        let m: HashMap<String, Vec<String>> = list
                            .into_iter()
                            .map(|u| (u.email, u.ips.into_iter().map(|i| i.ip).collect()))
                            .collect();
                        *self.online.write().unwrap() = m;
                    }
                    Err(_) => {
                        // fallback: online = had traffic within the last 2 intervals
                        let t = now() - 2 * iv as i64;
                        let names: HashMap<String, Vec<String>> = self
                            .db
                            .conn()
                            .prepare_cached("SELECT name FROM users WHERE last_seen>=?1")
                            .and_then(|mut st| {
                                st.query_map([t], |r| r.get::<_, String>(0))
                                    .map(|it| it.flatten().map(|n| (n, vec![])).collect())
                            })
                            .unwrap_or_default();
                        *self.online.write().unwrap() = names;
                    }
                }
            } else {
                self.online.write().unwrap().clear();
            }
            match self.db.periodic_resets(now()) {
                Ok(ids) if !ids.is_empty() => log!("periodic traffic reset: {} users", ids.len()),
                Err(e) => log!("traffic reset: {e}"),
                _ => {}
            }
            // expired/over-limit users are removed, extended ones are added back
            if let Err(e) = self.sync().await {
                err = e.0;
            }
            // right after an xray restart the API is still starting — keep the log quiet
            let fresh = now() - self.xray.status().started_at < 5;
            if !err.is_empty() && err != last_err && !fresh {
                log!("stats: {err}");
            }
            last_err = err;
        }
    }

    /// Restart xray automatically after a crash (with increasing backoff).
    pub async fn watch_exits(self: std::sync::Arc<Self>, mut rx: tokio::sync::mpsc::UnboundedReceiver<()>) {
        let mut backoff = 1u64;
        let mut last = 0i64;
        while rx.recv().await.is_some() {
            if now() - last > 120 {
                backoff = 1;
            }
            last = now();
            tokio::time::sleep(Duration::from_secs(backoff)).await;
            backoff = (backoff * 2).min(60);
            if self.xray.status().running {
                continue;
            }
            log!("restarting xray after a crash");
            if let Err(e) = self.apply_all().await {
                log!("failed to restart xray: {e}");
            }
        }
    }
}
