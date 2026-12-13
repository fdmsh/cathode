//! API for routing templates, exit servers, third-party subscriptions and one-click setups.

use super::{bad, ApiResult};
use crate::app::App;
use crate::db::{ExtSub, Inbound};
use crate::util::now;
use crate::{extsub, linkparse, log, routing, setup};
use axum::extract::{Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::Arc;

type St = State<Arc<App>>;

fn ext_json(e: &ExtSub) -> Value {
    let servers: Vec<Value> = e
        .link_list()
        .iter()
        .map(|l| match linkparse::parse(l) {
            Ok(s) => json!({"name": s.name, "proto": s.proto, "host": s.host, "port": s.port, "exit": s.outbound.is_some()}),
            Err(err) => json!({"name": l.chars().take(40).collect::<String>(), "error": err.0}),
        })
        .collect();
    json!({
        "id": e.id, "name": e.name, "url": e.url, "enabled": e.enabled,
        "as_outbound": e.as_outbound, "in_user_subs": e.in_user_subs, "update_hours": e.update_hours,
        "fetched_at": e.fetched_at, "error": e.error, "servers": servers
    })
}

pub async fn routing(State(app): St) -> ApiResult<Json<Value>> {
    let s = app.settings();
    let services: Vec<Value> = routing::SERVICES.iter().map(|(k, l, ..)| json!({"key": k, "label": l})).collect();
    let exits = app.exits(&s);
    let rejected: Vec<Value> =
        app.rejected_exits.lock().unwrap().values().map(|(n, e)| json!({"name": n, "error": e})).collect();
    let subs: Vec<Value> = app.db.ext_subs()?.iter().map(ext_json).collect();
    Ok(Json(json!({"services": services, "exits": exits, "rejected": rejected, "ext_subs": subs})))
}

/// Applies a change; if xray rejects the result, `undo` restores the previous state.
async fn apply_or_undo(app: &App, undo: impl FnOnce(&App)) -> ApiResult<()> {
    if let Err(e) = app.apply_all().await {
        undo(app);
        let _ = app.apply_all().await;
        return Err(e.into());
    }
    Ok(())
}

fn check_ext(e: &mut ExtSub) -> ApiResult<()> {
    e.url = e.url.trim().to_string();
    e.name = e.name.trim().to_string();
    if !(e.url.starts_with("https://") || e.url.starts_with("http://")) {
        return Err(bad("The subscription URL must start with https:// or http://"));
    }
    if e.name.is_empty() {
        e.name = e.url.split("://").nth(1).unwrap_or("").split(['/', ':', '?']).next().unwrap_or("subscription").to_string();
    }
    e.name = e.name.chars().take(64).collect();
    e.update_hours = if e.update_hours <= 0 { 6 } else { e.update_hours.clamp(1, 168) };
    Ok(())
}

pub async fn ext_create(State(app): St, Json(mut e): Json<ExtSub>) -> ApiResult<Json<Value>> {
    check_ext(&mut e)?;
    e.id = 0;
    let id = app.db.save_ext_sub(&e)?;
    log!("added third-party subscription \"{}\"", e.name);
    match extsub::refresh(&app, id).await {
        Ok(n) => Ok(Json(json!({"ok": true, "id": id, "count": n}))),
        Err(err) => Ok(Json(json!({"ok": true, "id": id, "count": 0, "error": err.0}))),
    }
}

pub async fn ext_update(State(app): St, Path(id): Path<i64>, Json(mut e): Json<ExtSub>) -> ApiResult<Json<Value>> {
    let old = app.db.ext_sub(id)?.ok_or_else(|| bad("Subscription not found"))?;
    check_ext(&mut e)?;
    e.id = id;
    app.db.save_ext_sub(&e)?;
    let exit_changed = (old.enabled && old.as_outbound) != (e.enabled && e.as_outbound);
    if exit_changed {
        apply_or_undo(&app, |a| {
            let _ = a.db.save_ext_sub(&old);
        })
        .await?;
    }
    if e.url != old.url {
        let _ = extsub::refresh(&app, id).await;
    }
    Ok(Json(json!({"ok": true})))
}

pub async fn ext_delete(State(app): St, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let old = app.db.ext_sub(id)?.ok_or_else(|| bad("Subscription not found"))?;
    app.db.delete_ext_sub(id)?;
    if old.enabled && old.as_outbound {
        app.apply_all().await?;
    }
    Ok(Json(json!({"ok": true})))
}

pub async fn ext_refresh(State(app): St, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let n = extsub::refresh(&app, id).await?;
    Ok(Json(json!({"ok": true, "count": n})))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct BundleReq {
    /// exit server: one or more links, or a subscription URL
    exit: String,
    services: Vec<String>,
}

/// Does an inbound like this preset already exist?
fn has_preset(inbounds: &[Inbound], kind: &str) -> bool {
    inbounds.iter().any(|i| {
        let net = i.stream["network"].as_str().unwrap_or("raw");
        let sec = i.stream["security"].as_str().unwrap_or("none");
        match kind {
            "reality" => i.protocol == "vless" && matches!(net, "raw" | "tcp") && sec == "reality",
            "xhttp" => i.protocol == "vless" && net == "xhttp" && sec == "reality",
            "trojan-reality" => i.protocol == "trojan" && sec == "reality",
            "ss2022" => i.protocol == "shadowsocks" && i.settings["method"].as_str().unwrap_or("").starts_with("2022-"),
            _ => true,
        }
    })
}

/// One-click setups: inbounds + routing in one go.
pub async fn bundle(State(app): St, Path(kind): Path<String>, Json(b): Json<BundleReq>) -> ApiResult<Json<Value>> {
    let old = app.settings();
    let mut ns = old.clone();
    let (presets, needs_exit): (&[&str], bool) = match kind.as_str() {
        "foreign" => (&["reality", "xhttp"], false),
        "bridge" => (&["reality"], true),
        "services" => (&[], true),
        "simple" => (&["ss2022"], false),
        _ => return Err(bad("Unknown setup")),
    };

    // exit servers: a subscription URL becomes a third-party subscription, links go to exit_links
    let mut created_sub: Option<i64> = None;
    let x = b.exit.trim();
    if needs_exit && !x.is_empty() {
        if x.starts_with("https://") || x.starts_with("http://") {
            let links = extsub::fetch(x).await?;
            if !links.iter().any(|l| linkparse::parse(l).map(|s| s.outbound.is_some()).unwrap_or(false)) {
                return Err(bad("The subscription has no servers xray can use as an exit"));
            }
            let mut e = ExtSub { url: x.to_string(), as_outbound: true, enabled: true, update_hours: 6, ..Default::default() };
            check_ext(&mut e)?;
            let id = app.db.save_ext_sub(&e)?;
            app.db.set_ext_sub_fetch(id, Some(&links.join("\n")), "")?;
            created_sub = Some(id);
        } else {
            let mut ok = vec![];
            for l in x.lines().map(str::trim).filter(|l| !l.is_empty()) {
                match linkparse::parse(l) {
                    Ok(s) if s.outbound.is_some() => ok.push(l.to_string()),
                    Ok(s) => return Err(bad(format!("{}:// links can't be used as an exit", s.proto))),
                    Err(e) => return Err(bad(format!("Bad link: {e}"))),
                }
            }
            ns.exit_links = ok.join("\n");
        }
    }
    if needs_exit && app.exits(&ns).is_empty() {
        if let Some(id) = created_sub {
            let _ = app.db.delete_ext_sub(id);
        }
        return Err(bad("Add an exit server first: paste its link or a subscription URL"));
    }

    match kind.as_str() {
        "foreign" => {
            ns.rt_block_ads = true;
            ns.block_torrent = true;
            ns.rt_block_quic = false;
            ns.rt_ru = "off".into();
            ns.rt_exit = "off".into();
            ns.rt_dns = "doh".into();
        }
        "bridge" => {
            ns.rt_exit = "except_ru".into();
            ns.rt_ru = "direct".into();
            ns.rt_block_ads = true;
            ns.rt_dns = "off".into();
        }
        "services" => {
            ns.rt_exit = "services".into();
            if !b.services.is_empty() {
                ns.rt_exit_services = b.services.clone();
            }
        }
        _ => {
            ns.rt_exit = "off".into();
            ns.rt_ru = "off".into();
            ns.rt_block_ads = false;
            ns.rt_dns = "off".into();
        }
    }
    ns.normalize();

    // missing inbounds are created from presets (on this server) and given to every user
    let inbounds: Vec<Inbound> = app.db.inbounds()?.into_iter().filter(|i| i.node_id == 0).collect();
    let mut created: Vec<i64> = vec![];
    let mut taken: HashSet<u16> = inbounds.iter().map(|i| i.port).collect();
    taken.insert(ns.panel_port);
    let todo: Vec<&str> = presets.iter().copied().filter(|k| !has_preset(&inbounds, k)).collect();
    let sni = if todo.iter().any(|k| *k != "ss2022") { setup::best_sni().await } else { String::new() };
    for k in todo {
        let ctx = setup::PresetCtx { sni: sni.clone(), taken_ports: taken.clone() };
        let Some(mut ib) = setup::preset(k, &ctx) else { continue };
        super::api::normalize_inbound(&app, &mut ib, 0)?;
        taken.insert(ib.port);
        let id = app.db.insert_inbound(&ib)?;
        app.db
            .conn()
            .execute("INSERT OR IGNORE INTO user_inbounds(user_id,inbound_id) SELECT id, ?1 FROM users", [id])
            .map_err(|e| bad(e.to_string()))?;
        created.push(id);
    }

    *app.settings.write().unwrap() = ns.clone();
    let undo_created = created.clone();
    let undo_old = old.clone();
    apply_or_undo(&app, move |a| {
        *a.settings.write().unwrap() = undo_old;
        for id in &undo_created {
            let _ = a.db.delete_inbound(*id);
        }
        if let Some(id) = created_sub {
            let _ = a.db.delete_ext_sub(id);
        }
    })
    .await?;
    ns.save(&app.db)?;
    log!("applied setup \"{kind}\" ({} new inbounds)", created.len());
    Ok(Json(json!({"ok": true, "created_inbounds": created.len(), "at": now()})))
}
