//! Panel side of nodes: config push, stats pull and connection state.
//!
//! Every node is handled on its own (own lock, own timeouts), so a slow or dead node
//! never holds up the panel, the local xray or the other nodes.

use crate::app::{host_for_url, App};
use crate::db::Node;
use crate::http::{self, Tls};
use crate::node::config_hash;
use crate::util::{now, Error, Result};
use crate::log;
use hyper::Method;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

#[derive(Default, Clone, Serialize)]
pub struct NodeState {
    /// the node answered the last request
    pub connected: bool,
    pub error: String,
    pub last_seen: i64,
    pub version: String,
    pub xray_version: String,
    pub running: bool,
    pub sys: Value,
    pub users_online: usize,
    pub speed_up: i64,
    pub speed_down: i64,
    #[serde(skip)]
    pub online: HashMap<String, Vec<String>>,
    #[serde(skip)]
    pub last_collect: i64,
}

fn opts(n: &Node, timeout: u64) -> http::Opts {
    http::Opts {
        timeout: Duration::from_secs(timeout),
        max_body: 16 << 20,
        tls: Tls::Pinned(n.pin.clone()),
        redirects: 0,
        headers: vec![("authorization".into(), format!("Bearer {}", n.token))],
        ..Default::default()
    }
}

pub enum CallErr {
    /// could not reach the node (network, TLS, timeout)
    Net(String),
    /// the node answered with an error
    Node(String),
}

async fn call2(n: &Node, method: Method, path: &str, body: Option<&Value>, timeout: u64) -> std::result::Result<Value, CallErr> {
    let url = format!("https://{}:{}/v1/{path}", host_for_url(&n.api_host), n.api_port);
    let (ctype, bytes) = match body {
        Some(v) => (Some("application/json"), bytes::Bytes::from(serde_json::to_vec(v).unwrap_or_default())),
        None => (None, bytes::Bytes::new()),
    };
    let r = http::request(method, &url, ctype, bytes, &opts(n, timeout)).await.map_err(|e| CallErr::Net(e.0))?;
    let v: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    if !r.ok() {
        let msg = v["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("HTTP {}", r.status));
        return Err(CallErr::Node(msg));
    }
    Ok(v)
}

/// One request to a node's API; non-2xx answers become errors with the node's message.
pub async fn call(n: &Node, method: Method, path: &str, body: Option<&Value>, timeout: u64) -> Result<Value> {
    call2(n, method, path, body, timeout).await.map_err(|e| match e {
        CallErr::Net(m) | CallErr::Node(m) => Error(m),
    })
}

/// Sends a node its config right away (inbounds on it changed). `Err` = the node refused
/// the config (the change should be rolled back); `Ok(Some(warning))` = the node is
/// unreachable, the change is kept and reaches the node once it is back.
pub async fn push_now(app: &App, node_id: i64) -> Result<Option<String>> {
    let n = app.db.node(node_id)?.ok_or("node not found")?;
    if !n.enabled {
        return Ok(Some(format!("node \"{}\" is disabled: the change applies once it is enabled", n.name)));
    }
    let lock = app.node_lock(node_id);
    let _g = lock.lock().await;
    let cfg = app.build_node_config(n.id)?;
    match call2(&n, Method::PUT, "config", Some(&cfg), 60).await {
        Ok(_) => Ok(None),
        Err(CallErr::Node(m)) => Err(Error(format!("node \"{}\" refused the config: {m}", n.name))),
        Err(CallErr::Net(m)) => {
            Ok(Some(format!("node \"{}\" is unreachable ({m}); the change applies once it is back", n.name)))
        }
    }
}

/// Pull stats, then make sure the node runs the config it should.
async fn round(app: &App, n: &Node) -> Result<()> {
    let v = call(n, Method::POST, "stats", None, 20).await?;
    let stats: Vec<(String, i64)> = serde_json::from_value(v["stats"].clone()).unwrap_or_default();
    let (tu, td) = app.ingest_stats(stats.iter().map(|(k, v)| (k.as_str(), *v)))?;
    let online: HashMap<String, Vec<String>> = serde_json::from_value(v["online"].clone()).unwrap_or_default();
    let t = now();
    {
        let mut st = app.node_state.write().unwrap();
        let s = st.entry(n.id).or_default();
        let dt = if s.last_collect > 0 { (t - s.last_collect).max(1) } else { 0 };
        if dt > 0 {
            s.speed_up = tu / dt;
            s.speed_down = td / dt;
        }
        s.last_collect = t;
        if !s.connected && s.last_seen > 0 {
            log!("node \"{}\": connected again", n.name);
        }
        s.connected = true;
        s.error.clear();
        s.last_seen = t;
        s.version = v["version"].as_str().unwrap_or("").into();
        s.xray_version = v["xray_version"].as_str().unwrap_or("").into();
        s.running = v["running"].as_bool().unwrap_or(false);
        s.sys = v["sys"].clone();
        s.users_online = online.len();
        s.online = online;
    }
    let want = app.build_node_config(n.id)?;
    if v["config_hash"].as_str() != Some(config_hash(&want).as_str()) {
        let r = call(n, Method::PUT, "config", Some(&want), 60).await?;
        if r["restarted"].as_bool() == Some(true) {
            log!("node \"{}\": config updated, xray restarted", n.name);
        }
    }
    Ok(())
}

/// Background loop: every stats interval, and right after any change in the panel.
pub async fn supervisor(app: Arc<App>) {
    loop {
        let iv = app.settings().stats_interval.clamp(2, 300) as u64;
        tokio::select! {
            _ = app.nodes_notify.notified() => {}
            _ = tokio::time::sleep(Duration::from_secs(iv)) => {}
        }
        let nodes = app.db.nodes().unwrap_or_default();
        {
            // forget nodes that were removed or disabled
            let live: Vec<i64> = nodes.iter().filter(|n| n.enabled).map(|n| n.id).collect();
            app.node_state.write().unwrap().retain(|id, _| live.contains(id));
        }
        for n in nodes.into_iter().filter(|n| n.enabled) {
            let Ok(guard) = app.node_lock(n.id).try_lock_owned() else { continue };
            let app = app.clone();
            tokio::spawn(async move {
                let _g = guard;
                let res = tokio::time::timeout(Duration::from_secs(90), round(&app, &n))
                    .await
                    .unwrap_or_else(|_| Err("timed out".into()));
                if let Err(e) = res {
                    let mut st = app.node_state.write().unwrap();
                    let s = st.entry(n.id).or_default();
                    if s.connected || s.error != e.0 {
                        log!("node \"{}\": {e}", n.name);
                    }
                    s.connected = false;
                    s.error = e.0;
                    s.online.clear();
                    s.users_online = 0;
                    s.speed_up = 0;
                    s.speed_down = 0;
                }
            });
        }
    }
}

/// Checks a key before saving a node: the node must answer with the pinned certificate.
pub async fn probe(n: &Node) -> Result<Value> {
    call(n, Method::GET, "state", None, 12).await
}

pub fn state_json(app: &App, n: &Node) -> Value {
    let st = app.node_state.read().unwrap().get(&n.id).cloned().unwrap_or_default();
    let inbounds = app.db.inbounds().unwrap_or_default().iter().filter(|i| i.node_id == n.id).count();
    let mut v = serde_json::to_value(n).unwrap_or(json!({}));
    v["state"] = serde_json::to_value(&st).unwrap_or(Value::Null);
    v["inbounds"] = inbounds.into();
    v
}
