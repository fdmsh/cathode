//! Nodes API.

use super::{bad, ApiResult};
use crate::app::App;
use crate::db::Node;
use crate::log;
use crate::node::Key;
use crate::nodes;
use axum::extract::{Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

type St = State<Arc<App>>;

pub async fn list(State(app): St) -> ApiResult<Json<Value>> {
    let v: Vec<Value> = app.db.nodes()?.iter().map(|n| nodes::state_json(&app, n)).collect();
    Ok(Json(json!(v)))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct NodeReq {
    name: String,
    /// connection key printed by `cathode node-key`; required when adding
    key: String,
    /// address for client links (defaults to the address in the key)
    host: String,
    enabled: Option<bool>,
}

fn clean_name(s: &str) -> String {
    s.trim().chars().take(48).collect()
}

pub async fn create(State(app): St, Json(r): Json<NodeReq>) -> ApiResult<Json<Value>> {
    let k = Key::decode(&r.key).map_err(|e| bad(e.0))?;
    if app.db.nodes()?.iter().any(|n| n.api_host == k.host && n.api_port == k.port) {
        return Err(bad("This node is already added"));
    }
    let host = if r.host.trim().is_empty() { k.host.clone() } else { r.host.trim().to_string() };
    let mut n = Node {
        id: 0,
        name: if clean_name(&r.name).is_empty() { k.host.clone() } else { clean_name(&r.name) },
        host,
        api_host: k.host,
        api_port: k.port,
        token: k.token,
        pin: k.pin,
        enabled: true,
    };
    let st = nodes::probe(&n).await.map_err(|e| bad(format!("Can't connect to the node: {e}")))?;
    n.id = app.db.save_node(&n)?;
    log!("added node \"{}\" ({}:{}, Cathode {})", n.name, n.api_host, n.api_port, st["version"].as_str().unwrap_or("?"));
    app.nodes_notify.notify_one();
    Ok(Json(json!({"ok": true, "id": n.id, "state": st})))
}

pub async fn update(State(app): St, Path(id): Path<i64>, Json(r): Json<NodeReq>) -> ApiResult<Json<Value>> {
    let mut n = app.db.node(id)?.ok_or_else(|| bad("Node not found"))?;
    if !clean_name(&r.name).is_empty() {
        n.name = clean_name(&r.name);
    }
    if !r.host.trim().is_empty() {
        n.host = r.host.trim().to_string();
    }
    if let Some(e) = r.enabled {
        n.enabled = e;
    }
    if !r.key.trim().is_empty() {
        // the node was reinstalled or moved: new address, token or certificate
        let k = Key::decode(&r.key).map_err(|e| bad(e.0))?;
        let mut t = n.clone();
        (t.api_host, t.api_port, t.token, t.pin) = (k.host, k.port, k.token, k.pin);
        nodes::probe(&t).await.map_err(|e| bad(format!("Can't connect to the node: {e}")))?;
        n = t;
    }
    app.db.save_node(&n)?;
    app.nodes_notify.notify_one();
    Ok(Json(json!({"ok": true})))
}

pub async fn delete(State(app): St, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let n = app.db.node(id)?.ok_or_else(|| bad("Node not found"))?;
    let count = app.db.inbounds()?.iter().filter(|i| i.node_id == id).count();
    if count > 0 {
        return Err(bad(format!("The node still has {count} inbound(s): delete them first")));
    }
    app.db.delete_node(id)?;
    log!("removed node \"{}\"", n.name);
    Ok(Json(json!({"ok": true})))
}

/// Push the config now and report the node's answer.
pub async fn sync(State(app): St, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let w = nodes::push_now(&app, id).await?;
    app.nodes_notify.notify_one();
    Ok(Json(json!({"ok": w.is_none(), "warning": w})))
}
