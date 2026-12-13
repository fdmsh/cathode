//! Panel REST API.

use super::{bad, cookie_value, token_hash, ApiErr, ApiResult, COOKIE};
use crate::app::{App, Settings};
use crate::db::{Inbound, ListQuery, User};
use crate::links;
use crate::setup;
use crate::util::{now, rand_str, uuid, valid_name, Result};
use crate::{bail, log};
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

type St = State<Arc<App>>;

// ================= passwords =================

pub fn hash_password(p: &str) -> String {
    use argon2::password_hash::{rand_core::OsRng, PasswordHasher, SaltString};
    let salt = SaltString::generate(&mut OsRng);
    argon2::Argon2::default()
        .hash_password(p.as_bytes(), &salt)
        .map(|h| h.to_string())
        .unwrap_or_default()
}

pub fn verify_password(p: &str, hash: &str) -> bool {
    use argon2::password_hash::{PasswordHash, PasswordVerifier};
    PasswordHash::new(hash)
        .map(|h| argon2::Argon2::default().verify_password(p.as_bytes(), &h).is_ok())
        .unwrap_or(false)
}

async fn verify_async(p: String, hash: String) -> bool {
    tokio::task::spawn_blocking(move || verify_password(&p, &hash)).await.unwrap_or(false)
}

// ================= login =================

#[derive(Deserialize)]
pub struct LoginReq {
    username: String,
    password: String,
}

pub async fn login(State(app): St, ConnectInfo(addr): ConnectInfo<SocketAddr>, Json(r): Json<LoginReq>) -> Response {
    let ip = addr.ip();
    {
        let f = app.login_fails.lock().unwrap();
        if let Some((n, t)) = f.get(&ip) {
            if *n >= 5 && now() - t < 900 {
                return ApiErr(StatusCode::TOO_MANY_REQUESTS, "Too many attempts. Please wait 15 minutes.".into())
                    .into_response();
            }
        }
    }
    let s = app.settings();
    let hash = app.db.get("admin_hash").unwrap_or_default();
    let ok = verify_async(r.password, hash).await && r.username == s.admin_user;
    if !ok {
        {
            let mut f = app.login_fails.lock().unwrap();
            let e = f.entry(ip).or_insert((0, now()));
            if now() - e.1 > 900 {
                *e = (0, now());
            }
            e.0 += 1;
            e.1 = now();
        }
        log!("failed login from {ip}");
        app.notify(format!("login-fail:{ip}"));
        tokio::time::sleep(Duration::from_millis(400)).await;
        return ApiErr(StatusCode::UNAUTHORIZED, "Invalid login or password".into()).into_response();
    }
    app.login_fails.lock().unwrap().remove(&ip);
    let token = rand_str(40);
    let max_age = 30 * 86400;
    if let Err(e) = app.db.session_add(&token_hash(&token), now() + max_age) {
        return ApiErr::from(e).into_response();
    }
    let secure = if s.tls_on() { "; Secure" } else { "" };
    let cookie = format!(
        "{COOKIE}={token}; Path={}; Max-Age={max_age}; HttpOnly; SameSite=Strict{secure}",
        s.panel_path
    );
    ([(header::SET_COOKIE, cookie)], Json(json!({"ok": true}))).into_response()
}

pub async fn logout(State(app): St, h: HeaderMap) -> Response {
    if let Some(t) = cookie_value(&h, COOKIE) {
        app.db.session_del(&token_hash(&t));
    }
    let s = app.settings();
    let cookie = format!("{COOKIE}=; Path={}; Max-Age=0; HttpOnly; SameSite=Strict", s.panel_path);
    ([(header::SET_COOKIE, cookie)], Json(json!({"ok": true}))).into_response()
}

pub async fn me(State(app): St) -> Json<Value> {
    let s = app.settings();
    Json(json!({"user": s.admin_user, "version": env!("CARGO_PKG_VERSION"), "xray": app.xray.version}))
}

#[derive(Deserialize)]
pub struct PasswordReq {
    old: String,
    new: String,
    #[serde(default)]
    username: String,
}

pub async fn password(State(app): St, Json(r): Json<PasswordReq>) -> ApiResult<Json<Value>> {
    let hash = app.db.get("admin_hash").unwrap_or_default();
    if !verify_async(r.old, hash).await {
        return Err(bad("Current password is incorrect"));
    }
    if r.new.chars().count() < 8 {
        return Err(bad("New password must be at least 8 characters long"));
    }
    let h = tokio::task::spawn_blocking(move || hash_password(&r.new)).await.unwrap_or_default();
    app.db.set("admin_hash", &h)?;
    let user = r.username.trim();
    if !user.is_empty() {
        let mut s = app.settings();
        s.admin_user = user.to_string();
        s.save(&app.db)?;
        *app.settings.write().unwrap() = s;
    }
    app.db.sessions_clear();
    Ok(Json(json!({"ok": true})))
}

// ================= status =================

pub async fn status(State(app): St) -> Json<Value> {
    let sys = app.sys.lock().unwrap().sample();
    let xs = app.xray.status();
    let n = now();
    let (total, active, disabled, expired, limited) = app.db.user_counts(n);
    let online = app.online_all().len();
    let days: Vec<Value> = app
        .db
        .traffic_days(30)
        .into_iter()
        .map(|(d, u, dn)| json!({"day": d, "up": u, "down": dn}))
        .collect();
    let (tu, td) = app.db.traffic_total();
    let xsys = if xs.running {
        app.xray.api.sys_stats().await.ok().map(|x| json!({"mem": x.sys, "alloc": x.alloc, "goroutines": x.num_goroutine, "uptime": x.uptime}))
    } else {
        None
    };
    Json(json!({
        "sys": sys,
        "xray": {
            "running": xs.running, "pid": xs.pid, "started_at": xs.started_at, "error": xs.error,
            "version": app.xray.version, "stats": xsys, "bin": app.xray.bin.display().to_string()
        },
        "users": {"total": total, "active": active, "disabled": disabled, "expired": expired, "limited": limited, "online": online},
        "traffic": {"up": tu, "down": td, "days": days,
            "speed_up": app.speed_up.load(std::sync::atomic::Ordering::Relaxed),
            "speed_down": app.speed_down.load(std::sync::atomic::Ordering::Relaxed)},
        "panel": {"started_at": app.started_at, "version": env!("CARGO_PKG_VERSION"), "now": n}
    }))
}

// ================= inbounds =================

pub async fn inbounds_list(State(app): St) -> ApiResult<Json<Value>> {
    let counts = app.db.inbound_user_counts();
    let list: Vec<Value> = app
        .db
        .inbounds()?
        .into_iter()
        .map(|i| {
            let mut v = serde_json::to_value(&i).unwrap();
            v["users"] = (*counts.get(&i.id).unwrap_or(&0)).into();
            v
        })
        .collect();
    Ok(Json(Value::Array(list)))
}

const PROTOCOLS: &[&str] = &["vless", "vmess", "trojan", "shadowsocks"];
const SS_METHODS: &[&str] = &[
    "2022-blake3-aes-128-gcm",
    "2022-blake3-aes-256-gcm",
    "aes-128-gcm",
    "aes-256-gcm",
    "chacha20-poly1305",
    "xchacha20-poly1305",
];

/// Validate and normalize an inbound before saving.
pub(crate) fn normalize_inbound(app: &App, ib: &mut Inbound, id: i64) -> Result<()> {
    ib.protocol = ib.protocol.trim().to_lowercase();
    if !PROTOCOLS.contains(&ib.protocol.as_str()) {
        bail!("Unsupported protocol: {}", ib.protocol);
    }
    if ib.port == 0 {
        bail!("Port is required");
    }
    ib.remark = ib.remark.trim().to_string();
    ib.tag = ib.tag.trim().to_string();
    if ib.tag.is_empty() {
        ib.tag = format!("{}-{}", ib.protocol, ib.port);
    }
    if !ib.tag.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) || ib.tag == "api" {
        bail!("Tag may contain only Latin letters, digits and -_.");
    }
    for v in [&mut ib.settings, &mut ib.stream, &mut ib.sniffing, &mut ib.extra] {
        if !v.is_object() {
            *v = json!({});
        }
    }
    let s = app.settings();
    if ib.node_id != 0 && app.db.node(ib.node_id)?.is_none() {
        bail!("Node not found");
    }
    if ib.node_id == 0 && ib.port == s.panel_port && (ib.listen.is_empty() || ib.listen == "0.0.0.0" || ib.listen == "::") {
        bail!("Port {} is used by the panel itself", ib.port);
    }
    let all = app.db.inbounds()?;
    for o in &all {
        if o.id == id {
            continue;
        }
        if o.tag == ib.tag {
            bail!("Tag \"{}\" is already in use", ib.tag);
        }
        if o.port == ib.port && o.listen == ib.listen && o.node_id == ib.node_id {
            bail!("Port {} is already used by inbound \"{}\"", ib.port, links::link_name(o));
        }
    }
    let all: Vec<Inbound> = all.into_iter().filter(|o| o.node_id == ib.node_id).collect();
    // the port must not be taken by other programs (our own xray ports don't count)
    let ours: HashSet<u16> = all.iter().filter(|o| o.enabled).map(|o| o.port).collect();
    if ib.node_id == 0 && ib.enabled && !ours.contains(&ib.port) && crate::sys::busy_ports().contains(&ib.port) {
        bail!("Port {} is already taken by another program on the server", ib.port);
    }
    // protocol-specific checks
    if ib.protocol == "shadowsocks" {
        let m = ib.ss_method().to_string();
        let m = if m.is_empty() { "2022-blake3-aes-128-gcm".to_string() } else { m };
        if !SS_METHODS.contains(&m.as_str()) {
            bail!("Unsupported Shadowsocks method: {m}");
        }
        ib.settings["method"] = m.clone().into();
        if crate::xray::config::is_ss2022(&m) {
            let need = crate::xray::config::ss2022_key_len(&m);
            let cur = ib.settings.get("password").and_then(Value::as_str).unwrap_or("");
            let ok = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, cur)
                .map(|b| b.len() == need)
                .unwrap_or(false);
            if !ok {
                let key: Vec<u8> = (0..need).map(|_| rand::random::<u8>()).collect();
                ib.settings["password"] = crate::util::b64(&key).into();
            }
        } else if let Some(o) = ib.settings.as_object_mut() {
            o.remove("password");
        }
        if ib.settings.get("network").is_none() {
            ib.settings["network"] = "tcp,udp".into();
        }
    }
    let sec = ib.stream.get("security").and_then(Value::as_str).unwrap_or("none").to_string();
    let net = ib.stream.get("network").and_then(Value::as_str).unwrap_or("raw").to_string();
    if sec == "reality" {
        let rs = &mut ib.stream["realitySettings"];
        if !rs.is_object() {
            *rs = json!({});
        }
        let pk = rs.get("privateKey").and_then(Value::as_str).unwrap_or("").to_string();
        let public = match setup::reality_public(&pk) {
            Some(p) => p,
            None => {
                let (pr, pu) = setup::reality_keys();
                rs["privateKey"] = pr.into();
                pu
            }
        };
        let names = rs.get("serverNames").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
        if names == 0 {
            bail!("Reality needs an SNI (camouflage domain)");
        }
        if rs.get("target").is_none() && rs.get("dest").is_none() {
            let sni = rs["serverNames"][0].as_str().unwrap_or("").to_string();
            rs["target"] = format!("{sni}:443").into();
        }
        if rs.get("shortIds").and_then(Value::as_array).map(|a| a.is_empty()).unwrap_or(true) {
            rs["shortIds"] = json!([crate::util::rand_hex(8)]);
        }
        ib.extra["publicKey"] = public.into();
    }
    // Vision works only over raw/tcp with TLS or Reality
    if ib.protocol == "vless" {
        let flow = ib.flow().to_string();
        if !flow.is_empty() && !((net == "raw" || net == "tcp") && (sec == "tls" || sec == "reality")) {
            ib.extra["flow"] = "".into();
        }
    }
    Ok(())
}

/// Apply an inbound change; if xray rejects it, restore the previous state.
async fn apply_or_rollback<F: FnOnce(&App)>(app: &App, rollback: F) -> ApiResult<()> {
    if let Err(e) = app.apply_all().await {
        rollback(app);
        if let Err(e2) = app.apply_all().await {
            log!("rollback failed too: {e2}");
        }
        return Err(e.into());
    }
    Ok(())
}

pub async fn inbound_create(State(app): St, Json(mut ib): Json<Inbound>) -> ApiResult<Json<Value>> {
    normalize_inbound(&app, &mut ib, 0)?;
    let id = app.db.insert_inbound(&ib)?;
    // a new inbound is given to all users right away (unless told otherwise)
    let attach = ib.extra.get("attach_all").and_then(Value::as_bool).unwrap_or(true);
    if attach {
        app.db.conn().execute(
            "INSERT OR IGNORE INTO user_inbounds(user_id,inbound_id) SELECT id, ?1 FROM users",
            [id],
        ).map_err(|e| bad(e.to_string()))?;
    }
    let warning = if ib.node_id != 0 {
        match crate::nodes::push_now(&app, ib.node_id).await {
            Ok(w) => w,
            Err(e) => {
                let _ = app.db.delete_inbound(id);
                return Err(e.into());
            }
        }
    } else {
        apply_or_rollback(&app, |a| {
            let _ = a.db.delete_inbound(id);
        })
        .await?;
        None
    };
    log!("created inbound {} ({}:{})", ib.tag, ib.protocol, ib.port);
    Ok(Json(json!({"ok": true, "id": id, "warning": warning})))
}

pub async fn inbound_update(State(app): St, Path(id): Path<i64>, Json(mut ib): Json<Inbound>) -> ApiResult<Json<Value>> {
    let old = app.db.inbound(id)?.ok_or_else(|| bad("Inbound not found"))?;
    ib.id = id;
    ib.node_id = old.node_id; // an inbound stays on its server
    normalize_inbound(&app, &mut ib, id)?;
    app.db.update_inbound(&ib)?;
    let mut warning = None;
    if ib.node_id != 0 {
        match crate::nodes::push_now(&app, ib.node_id).await {
            Ok(w) => warning = w,
            Err(e) => {
                let _ = app.db.update_inbound(&old);
                return Err(e.into());
            }
        }
    } else {
        apply_or_rollback(&app, |a| {
            let _ = a.db.update_inbound(&old);
        })
        .await?;
    }
    Ok(Json(json!({"ok": true, "warning": warning})))
}

pub async fn inbound_delete(State(app): St, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let old = app.db.inbound(id)?.ok_or_else(|| bad("Inbound not found"))?;
    app.db.delete_inbound(id)?;
    if old.node_id != 0 {
        // nothing to roll back: a node that missed this catches up on its next round
        let w = crate::nodes::push_now(&app, old.node_id).await.unwrap_or_else(|e| Some(e.0));
        return Ok(Json(json!({"ok": true, "warning": w})));
    }
    app.apply_all().await?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
pub struct PresetQ {
    #[serde(default)]
    sni: String,
    #[serde(default)]
    node: i64,
}

/// SNI checks must run where the inbound will be: on the node for node inbounds.
async fn node_sni(app: &App, node_id: i64, domains: &str) -> ApiResult<Value> {
    let n = app.db.node(node_id)?.ok_or_else(|| bad("Node not found"))?;
    let path = if domains.is_empty() { "sni".to_string() } else { format!("sni?domains={}", crate::util::pct(domains)) };
    crate::nodes::call(&n, hyper::Method::GET, &path, None, 60)
        .await
        .map_err(|e| bad(format!("Node \"{}\": {e}", n.name)))
}

pub async fn preset(State(app): St, Path(kind): Path<String>, Query(q): Query<PresetQ>) -> ApiResult<Json<Value>> {
    let mut taken: HashSet<u16> = app.db.inbounds()?.iter().filter(|i| i.node_id == q.node).map(|i| i.port).collect();
    if q.node == 0 {
        taken.insert(app.settings().panel_port);
    }
    let needs_sni = kind != "ss2022";
    let sni = if !q.sni.is_empty() || !needs_sni {
        q.sni
    } else if q.node != 0 {
        node_sni(&app, q.node, "").await?["best"].as_str().unwrap_or("").to_string()
    } else {
        setup::best_sni().await
    };
    let mut ib = setup::preset(&kind, &setup::PresetCtx { sni, taken_ports: taken })
        .ok_or_else(|| bad("Unknown preset"))?;
    ib.node_id = q.node;
    Ok(Json(serde_json::to_value(ib).unwrap()))
}

#[derive(Deserialize)]
pub struct SniQ {
    #[serde(default)]
    domains: String,
    #[serde(default)]
    node: i64,
}

pub async fn sni_scan(State(app): St, Query(q): Query<SniQ>) -> ApiResult<Json<Value>> {
    if q.node != 0 {
        let d = if q.domains.trim().is_empty() { setup::SNI_CANDIDATES.join(",") } else { q.domains.clone() };
        return Ok(Json(node_sni(&app, q.node, &d).await?));
    }
    let list: Vec<String> = if q.domains.trim().is_empty() {
        setup::SNI_CANDIDATES.iter().map(|s| s.to_string()).collect()
    } else {
        q.domains
            .split([',', ' ', '\n'])
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty() && s.len() < 254)
            .take(30)
            .collect()
    };
    Ok(Json(serde_json::to_value(setup::sni_scan(&list).await).unwrap()))
}

pub async fn reality_keys() -> Json<Value> {
    let (pr, pu) = setup::reality_keys();
    Json(json!({"privateKey": pr, "publicKey": pu, "shortId": crate::util::rand_hex(8)}))
}

// ================= users =================

#[derive(Deserialize)]
pub struct UsersQ {
    #[serde(default)]
    q: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    sort: String,
    #[serde(default)]
    offset: i64,
    #[serde(default)]
    limit: i64,
}

fn user_json(app: &App, s: &Settings, u: &User, n: i64) -> Value {
    let mut v = serde_json::to_value(u).unwrap();
    v["status"] = u.status(n).into();
    v["online"] = app.is_online(&u.name).into();
    v["ips"] = app.online_ips(&u.name).into();
    v["sub_url"] = s.sub_url(&u.sub_token).into();
    if let Some(o) = v.as_object_mut() {
        o.remove("secret");
    }
    v
}

pub async fn users_list(State(app): St, Query(q): Query<UsersQ>) -> ApiResult<Json<Value>> {
    let lq = ListQuery {
        q: q.q.trim().to_string(),
        status: q.status,
        sort: q.sort,
        offset: q.offset,
        limit: if q.limit <= 0 { 50 } else { q.limit },
    };
    let online = app.online_all();
    let (total, items) = app.db.list_users(&lq, &|n| online.contains_key(n))?;
    let s = app.settings();
    let n = now();
    let items: Vec<Value> = items.iter().map(|u| user_json(&app, &s, u, n)).collect();
    Ok(Json(json!({"total": total, "items": items})))
}

pub async fn user_get(State(app): St, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let u = app.db.user(id)?.ok_or_else(|| bad("User not found"))?;
    let s = app.settings();
    let inbounds = app.db.inbounds()?;
    let mut v = user_json(&app, &s, &u, now());
    let l: Vec<Value> = links::user_links(&inbounds, &u, &s.server_host, &app.node_hosts())
        .into_iter()
        .map(|(name, uri)| json!({"name": name, "uri": uri}))
        .collect();
    v["links"] = Value::Array(l);
    Ok(Json(v))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct UserIn {
    name: String,
    enabled: Option<bool>,
    limit_bytes: i64,
    expire_at: i64,
    hold_days: i64,
    reset_days: i64,
    note: String,
    inbounds: Option<Vec<i64>>,
    /// Bulk creation: `count` users named with `prefix`
    count: i64,
    prefix: String,
}

fn apply_user_fields(u: &mut User, r: &UserIn, all_inbounds: &[i64]) -> Result<()> {
    if let Some(e) = r.enabled {
        u.enabled = e;
    }
    if r.limit_bytes < 0 || r.expire_at < 0 || r.hold_days < 0 || r.reset_days < 0 {
        bail!("Negative values are not allowed");
    }
    u.limit_bytes = r.limit_bytes;
    let reset_changed = u.reset_days != r.reset_days;
    u.reset_days = r.reset_days;
    if u.reset_days == 0 {
        u.next_reset_at = 0;
    } else if reset_changed || u.next_reset_at == 0 {
        u.next_reset_at = now() + u.reset_days * 86400;
    }
    u.expire_at = r.expire_at;
    u.hold_days = if r.expire_at > 0 { 0 } else { r.hold_days };
    u.note = r.note.trim().chars().take(500).collect();
    u.inbounds = match &r.inbounds {
        Some(v) => v.iter().copied().filter(|i| all_inbounds.contains(i)).collect(),
        None => all_inbounds.to_vec(),
    };
    Ok(())
}

pub async fn user_create(State(app): St, Json(r): Json<UserIn>) -> ApiResult<Json<Value>> {
    let all: Vec<i64> = app.db.inbounds()?.iter().map(|i| i.id).collect();
    let mut names = vec![];
    if r.count > 1 {
        let count = r.count.min(1000);
        let prefix = if r.prefix.trim().is_empty() { "user".to_string() } else { r.prefix.trim().to_string() };
        let mut i = 1;
        while names.len() < count as usize {
            let n = format!("{prefix}{i:03}");
            if !app.db.name_exists(&n, 0) {
                names.push(n);
            }
            i += 1;
        }
    } else {
        let n = if r.name.trim().is_empty() {
            format!("user-{}", crate::util::rand_lower(5))
        } else {
            r.name.trim().to_string()
        };
        names.push(n);
    }
    let mut ids = vec![];
    for name in names {
        if !valid_name(&name) {
            return Err(bad("Name: letters, digits and _ - . @ (up to 64 characters)"));
        }
        if app.db.name_exists(&name, 0) {
            return Err(bad(format!("User \"{name}\" already exists")));
        }
        let mut u = User {
            name,
            uuid: uuid(),
            secret: rand_str(20),
            sub_token: rand_str(24),
            enabled: true,
            ..Default::default()
        };
        apply_user_fields(&mut u, &r, &all)?;
        ids.push(app.db.insert_user(&u)?);
    }
    app.sync().await?;
    Ok(Json(json!({"ok": true, "ids": ids})))
}

pub async fn user_update(State(app): St, Path(id): Path<i64>, Json(r): Json<UserIn>) -> ApiResult<Json<Value>> {
    let mut u = app.db.user(id)?.ok_or_else(|| bad("User not found"))?;
    let all: Vec<i64> = app.db.inbounds()?.iter().map(|i| i.id).collect();
    let name = r.name.trim();
    if !name.is_empty() && name != u.name {
        if !valid_name(name) {
            return Err(bad("Name: letters, digits and _ - . @ (up to 64 characters)"));
        }
        if app.db.name_exists(name, id) {
            return Err(bad(format!("User \"{name}\" already exists")));
        }
        u.name = name.to_string();
    }
    apply_user_fields(&mut u, &r, &all)?;
    app.db.update_user(&u)?;
    app.sync().await?;
    Ok(Json(json!({"ok": true})))
}

pub async fn user_delete(State(app): St, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    app.db.delete_user(id)?;
    app.sync().await?;
    Ok(Json(json!({"ok": true})))
}

pub async fn user_reset(State(app): St, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let mut u = app.db.user(id)?.ok_or_else(|| bad("User not found"))?;
    u.up = 0;
    u.down = 0;
    app.db.update_user(&u)?;
    app.sync().await?;
    Ok(Json(json!({"ok": true})))
}

/// Re-issue keys: old links and the old subscription stop working.
pub async fn user_revoke(State(app): St, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let mut u = app.db.user(id)?.ok_or_else(|| bad("User not found"))?;
    u.uuid = uuid();
    u.secret = rand_str(20);
    u.sub_token = rand_str(24);
    app.db.update_user(&u)?;
    app.sync().await?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
pub struct BulkReq {
    ids: Vec<i64>,
    action: String,
    #[serde(default)]
    days: i64,
}

pub async fn users_bulk(State(app): St, Json(r): Json<BulkReq>) -> ApiResult<Json<Value>> {
    let mut n = 0;
    for id in &r.ids {
        if r.action == "delete" {
            app.db.delete_user(*id)?;
            n += 1;
            continue;
        }
        let Some(mut u) = app.db.user(*id)? else { continue };
        match r.action.as_str() {
            "enable" => u.enabled = true,
            "disable" => u.enabled = false,
            "reset" => {
                u.up = 0;
                u.down = 0;
            }
            "extend" => {
                let base = if u.expire_at > now() { u.expire_at } else { now() };
                u.expire_at = base + r.days.max(1) * 86400;
            }
            _ => return Err(bad("Unknown action")),
        }
        app.db.update_user(&u)?;
        n += 1;
    }
    app.sync().await?;
    Ok(Json(json!({"ok": true, "count": n})))
}

// ================= QR =================

#[derive(Deserialize)]
pub struct QrQ {
    text: String,
}

pub fn qr_svg(text: &str) -> Option<String> {
    let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::L).ok()?;
    Some(
        code.render::<qrcode::render::svg::Color>()
            .min_dimensions(200, 200)
            .quiet_zone(true)
            .dark_color(qrcode::render::svg::Color("#000000"))
            .light_color(qrcode::render::svg::Color("#ffffff"))
            .build(),
    )
}

pub async fn qr(Query(q): Query<QrQ>) -> Response {
    match qr_svg(&q.text) {
        Some(svg) => ([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "private, max-age=3600")], svg)
            .into_response(),
        None => bad("Text is too long for a QR code").into_response(),
    }
}

// ================= settings =================

pub async fn settings_get(State(app): St) -> Json<Value> {
    let s = app.settings();
    let mut v = serde_json::to_value(&s).unwrap();
    // the bot token is write-only
    v["tg_token_set"] = (!s.tg_token.is_empty()).into();
    v["tg_token"] = "".into();
    v["xray_found"] = app.xray.bin.is_file().into();
    v["xray_path"] = app.xray.bin.display().to_string().into();
    v["xray_version"] = app.xray.version.clone().into();
    v["data_dir"] = app.data_dir.display().to_string().into();
    Json(v)
}

fn valid_path(p: &str) -> bool {
    p.chars().all(|c| c.is_ascii_alphanumeric() || "-_/".contains(c))
}

pub async fn settings_put(State(app): St, Json(mut ns): Json<Settings>) -> ApiResult<Json<Value>> {
    let old = app.settings();
    // empty = keep the current token, "-" = remove it
    match ns.tg_token.trim() {
        "" => ns.tg_token = old.tg_token.clone(),
        "-" => ns.tg_token.clear(),
        t if !t.contains(':') => return Err(bad("This doesn't look like a bot token (get one from @BotFather)")),
        _ => {}
    }
    ns.normalize();
    if !valid_path(&ns.panel_path) || !valid_path(&ns.sub_path) {
        return Err(bad("Paths may contain only Latin letters, digits, - and _"));
    }
    if ns.panel_path == ns.sub_path {
        return Err(bad("Panel path and subscription path must differ"));
    }
    if ns.sub_path.starts_with(&ns.panel_path) && ns.panel_path != "/" {
        return Err(bad("Subscription path must not be inside the panel path"));
    }
    if ns.panel_port == 0 {
        return Err(bad("Invalid panel port"));
    }
    if ns.panel_port != old.panel_port {
        if crate::sys::busy_ports().contains(&ns.panel_port) {
            return Err(bad(format!("Port {} is already taken", ns.panel_port)));
        }
        if app.db.inbounds()?.iter().any(|i| i.port == ns.panel_port && i.node_id == 0) {
            return Err(bad(format!("Port {} is used by an inbound", ns.panel_port)));
        }
    }
    if ns.panel_tls == "custom" && (!std::path::Path::new(&ns.tls_cert).is_file() || !std::path::Path::new(&ns.tls_key).is_file()) {
        return Err(bad("Certificate/key files not found"));
    }
    if ns.panel_tls == "custom" {
        // check up front: an unreadable certificate would otherwise leave the panel without HTTPS
        axum_server::tls_rustls::RustlsConfig::from_pem_file(&ns.tls_cert, &ns.tls_key)
            .await
            .map_err(|e| bad(format!("Certificate is invalid or not readable: {e}")))?;
    }
    for (name, t) in [("outbounds", &ns.custom_outbounds), ("rules", &ns.custom_rules)] {
        if !t.trim().is_empty() {
            let v: Value = serde_json::from_str(t).map_err(|e| bad(format!("custom {name}: {e}")))?;
            if !v.is_array() {
                return Err(bad(format!("custom {name}: a JSON array [...] is required")));
            }
        }
    }
    if !["debug", "info", "warning", "error", "none"].contains(&ns.xray_loglevel.as_str()) {
        ns.xray_loglevel = "warning".into();
    }
    // admin_user and xray_bin are changed separately
    ns.admin_user = old.admin_user.clone();
    ns.xray_bin = old.xray_bin.clone();

    let xray_changed = ns.block_private != old.block_private
        || ns.block_torrent != old.block_torrent
        || ns.rt_block_ads != old.rt_block_ads
        || ns.rt_block_quic != old.rt_block_quic
        || ns.rt_ru != old.rt_ru
        || ns.rt_exit != old.rt_exit
        || ns.rt_exit_services != old.rt_exit_services
        || ns.rt_dns != old.rt_dns
        || ns.exit_links != old.exit_links
        || ns.tg_via_exit != old.tg_via_exit
        || ns.server_host != old.server_host
        || ns.xray_loglevel != old.xray_loglevel
        || ns.custom_outbounds != old.custom_outbounds
        || ns.custom_rules != old.custom_rules;
    let web_changed = ns.panel_port != old.panel_port
        || ns.panel_path != old.panel_path
        || ns.panel_listen != old.panel_listen
        || ns.panel_tls != old.panel_tls
        || ns.tls_cert != old.tls_cert
        || ns.tls_key != old.tls_key
        || ns.sub_path != old.sub_path;

    *app.settings.write().unwrap() = ns.clone();
    if xray_changed {
        if let Err(e) = app.apply_all().await {
            *app.settings.write().unwrap() = old;
            let _ = app.apply_all().await;
            return Err(e.into());
        }
    }
    ns.save(&app.db)?;
    if ns.server_host != old.server_host && ns.panel_tls == "self" {
        // the self-signed certificate is re-issued for the new address
        let _ = std::fs::remove_file(app.data_dir.join("panel.crt"));
        let _ = std::fs::remove_file(app.data_dir.join("panel.key"));
    }
    if web_changed || (ns.server_host != old.server_host && ns.panel_tls == "self") {
        let a = app.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(600)).await;
            a.web_restart.notify_one();
        });
    }
    Ok(Json(json!({"ok": true, "web_restart": web_changed, "panel_url": ns.panel_url()})))
}

pub async fn telegram_test(State(app): St) -> ApiResult<Json<Value>> {
    let name = crate::tgbot::test(&app).await.map_err(|e| bad(e.0))?;
    Ok(Json(json!({"ok": true, "bot": name})))
}

pub async fn detect_ip() -> Json<Value> {
    Json(json!({"ip": setup::public_ip().await}))
}

// ================= xray =================

pub async fn xray_restart(State(app): St) -> ApiResult<Json<Value>> {
    app.apply_all().await?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
pub struct LogsQ {
    #[serde(default)]
    n: usize,
}

pub async fn xray_logs(State(app): St, Query(q): Query<LogsQ>) -> Json<Value> {
    let n = if q.n == 0 { 200 } else { q.n.min(600) };
    Json(json!({"lines": app.xray.logs(n)}))
}

pub async fn xray_config(State(app): St) -> ApiResult<Json<Value>> {
    let (cfg, _) = app.build_config()?;
    Ok(Json(cfg))
}

pub async fn backup(State(app): St) -> ApiResult<Response> {
    let path = app.data_dir.join(format!("backup-{}.db", rand_str(8)));
    app.db.backup_to(&path)?;
    let data = tokio::fs::read(&path).await.map_err(|e| bad(e.to_string()))?;
    let _ = tokio::fs::remove_file(&path).await;
    let (y, m, d) = crate::util::civil_from_days(now() / 86400);
    let name = format!("attachment; filename=\"cathode-backup-{y:04}{m:02}{d:02}.db\"");
    Ok((
        [(header::CONTENT_TYPE, "application/octet-stream".to_string()), (header::CONTENT_DISPOSITION, name)],
        data,
    )
        .into_response())
}

