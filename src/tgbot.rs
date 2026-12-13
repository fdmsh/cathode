//! Telegram bot for the administrator: status, users, inbounds, nodes, notifications.
//!
//! Long polling (no webhook, no public URL needed). Only the numeric Telegram user IDs in
//! the settings may use it. The bot token is never logged.

use crate::app::{App, Settings};
use crate::db::{ListQuery, User};
use crate::http;
use crate::util::{civil_from_days, html_escape, human_bytes, now, rand_str, uuid, valid_name, Error, Result};
use crate::log;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GB: i64 = 1 << 30;
const PAGE: i64 = 8;

fn tr(s: &Settings, en: &'static str, ru: &'static str) -> &'static str {
    if s.tg_lang == "ru" {
        ru
    } else {
        en
    }
}

fn date(ts: i64) -> String {
    let (y, m, d) = civil_from_days(ts.div_euclid(86400));
    format!("{d:02}.{m:02}.{y}")
}

fn ago(s: &Settings, ts: i64) -> String {
    if ts == 0 {
        return "—".into();
    }
    let d = now() - ts;
    let ru = s.tg_lang == "ru";
    match d {
        _ if d < 60 => (if ru { "только что" } else { "just now" }).into(),
        _ if d < 3600 => format!("{} {}", d / 60, if ru { "мин назад" } else { "min ago" }),
        _ if d < 86400 => format!("{} {}", d / 3600, if ru { "ч назад" } else { "h ago" }),
        _ => format!("{} {}", d / 86400, if ru { "дн. назад" } else { "d ago" }),
    }
}

// ---------------------------------------------------------------- Telegram API

fn opts(app: &App, s: &Settings, timeout: u64) -> http::Opts {
    let mut o = http::Opts { timeout: Duration::from_secs(timeout), max_body: 4 << 20, ..Default::default() };
    // through the local tunnel to api.telegram.org (it goes out via the exit server)
    if s.tg_api == "https://api.telegram.org" && app.tg_tunnel(s, app.exits(s).len()) {
        o.connect_to = Some(SocketAddr::from(([127, 0, 0, 1], app.tg_port)));
    }
    o
}

fn url(s: &Settings, method: &str) -> String {
    format!("{}/bot{}/{method}", s.tg_api, s.tg_token)
}

/// The token is part of every URL: make sure it never ends up in an error message.
fn scrub(s: &Settings, e: Error) -> Error {
    if s.tg_token.is_empty() {
        e
    } else {
        Error(e.0.replace(&s.tg_token, "***"))
    }
}

fn result(r: http::Resp) -> Result<Value> {
    let v: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    if v["ok"].as_bool() != Some(true) {
        let d = v["description"].as_str().map(str::to_string).unwrap_or_else(|| format!("HTTP {}", r.status));
        return Err(Error(d));
    }
    Ok(v["result"].clone())
}

async fn call(app: &App, s: &Settings, method: &str, body: Value, timeout: u64) -> Result<Value> {
    let r = http::post_json(&url(s, method), &body, &opts(app, s, timeout)).await.map_err(|e| scrub(s, e))?;
    result(r).map_err(|e| scrub(s, e))
}

/// Sends a file (sendPhoto / sendDocument) as multipart/form-data.
async fn upload(app: &App, s: &Settings, method: &str, field: &str, chat: i64, file: &str, data: Vec<u8>, caption: &str) -> Result<Value> {
    let b = format!("----cathode{}", rand_str(16));
    let mut body = Vec::with_capacity(data.len() + 512);
    for (k, v) in [("chat_id", chat.to_string()), ("caption", caption.to_string()), ("parse_mode", "HTML".to_string())] {
        body.extend_from_slice(format!("--{b}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes());
    }
    body.extend_from_slice(
        format!("--{b}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{file}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(&data);
    body.extend_from_slice(format!("\r\n--{b}--\r\n").as_bytes());
    let ct = format!("multipart/form-data; boundary={b}");
    let r = http::request(hyper::Method::POST, &url(s, method), Some(&ct), body.into(), &opts(app, s, 60)).await.map_err(|e| scrub(s, e))?;
    result(r).map_err(|e| scrub(s, e))
}

type Kb = Vec<Vec<(String, String)>>;

fn markup(kb: &Kb) -> Value {
    json!({"inline_keyboard": kb.iter().map(|row| row.iter().map(|(t, d)| json!({"text": t, "callback_data": d})).collect::<Vec<_>>()).collect::<Vec<_>>()})
}

fn btn(t: impl Into<String>, d: impl Into<String>) -> (String, String) {
    (t.into(), d.into())
}

/// Telegram's limit is 4096 characters: cut at a line break (every line closes its own tags).
fn fit(text: &str) -> String {
    if text.chars().count() <= 4000 {
        return text.to_string();
    }
    let mut out = String::new();
    for line in text.split('\n') {
        if out.chars().count() + line.chars().count() > 3990 {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out + "…"
}

/// Shows a screen: edits the message the button was on, or sends a new one.
async fn show(app: &App, s: &Settings, chat: i64, msg: Option<i64>, text: &str, kb: &Kb) -> Result<()> {
    let text = fit(text);
    let mut body = json!({"chat_id": chat, "text": text, "parse_mode": "HTML", "disable_web_page_preview": true, "reply_markup": markup(kb)});
    if let Some(m) = msg {
        body["message_id"] = m.into();
        match call(app, s, "editMessageText", body.clone(), 20).await {
            Ok(_) => return Ok(()),
            Err(e) if e.0.contains("message is not modified") => return Ok(()),
            Err(_) => {
                body.as_object_mut().unwrap().remove("message_id");
            }
        }
    }
    call(app, s, "sendMessage", body, 20).await.map(|_| ())
}

async fn send(app: &App, s: &Settings, chat: i64, text: &str) -> Result<()> {
    call(app, s, "sendMessage", json!({"chat_id": chat, "text": fit(text), "parse_mode": "HTML", "disable_web_page_preview": true}), 20)
        .await
        .map(|_| ())
}

/// A message to every admin (notifications).
pub async fn broadcast(app: &App, text: &str) -> Result<()> {
    let s = app.settings();
    if s.tg_token.is_empty() {
        return Ok(());
    }
    let mut last = Ok(());
    for id in s.tg_admin_ids() {
        if let Err(e) = send(app, &s, id, text).await {
            last = Err(e);
        }
    }
    last
}

/// "Send a test message" from the settings page.
pub async fn test(app: &App) -> Result<String> {
    let s = app.settings();
    if s.tg_token.is_empty() {
        return Err("Set the bot token first".into());
    }
    if s.tg_admin_ids().is_empty() {
        return Err("The token is saved. Now add your numeric Telegram ID: message the bot and it replies with it".into());
    }
    let me = call(app, &s, "getMe", json!({}), 20).await.map_err(|e| Error(format!("Telegram: {e}")))?;
    let name = me["username"].as_str().unwrap_or("").to_string();
    for id in s.tg_admin_ids() {
        send(app, &s, id, tr(&s, "✅ Cathode bot is connected. Send /menu", "✅ Бот Cathode подключён. Отправьте /menu"))
            .await
            .map_err(|e| Error(format!("{e} (chat {id}: has this user pressed Start in the bot?)")))?;
    }
    Ok(name)
}

// ---------------------------------------------------------------- screens

fn status_icon(st: &str) -> &'static str {
    match st {
        "active" => "🟢",
        "expired" => "⏳",
        "limited" => "📊",
        _ => "⏸",
    }
}

fn main_screen(app: &App, s: &Settings) -> (String, Kb) {
    let n = now();
    let (total, active, _dis, expired, limited) = app.db.user_counts(n);
    let online = app.online_all().len();
    let xs = app.xray.status();
    let today = app.db.traffic_days(1).into_iter().find(|x| x.0 == n / 86400).map(|(_, u, d)| (u, d)).unwrap_or((0, 0));
    let sys = app.sys.lock().unwrap().sample();
    let nodes = app.db.nodes().unwrap_or_default();
    let (ne, nc) = {
        let st = app.node_state.read().unwrap();
        let en: Vec<_> = nodes.iter().filter(|x| x.enabled).collect();
        (en.len(), en.iter().filter(|x| st.get(&x.id).map(|z| z.connected).unwrap_or(false)).count())
    };
    let ru = s.tg_lang == "ru";
    let mut t = format!(
        "<b>Cathode</b> · xray {} {}\n\n👥 {} {total} · {} {active} · {} <b>{online}</b>\n",
        app.xray.version,
        if xs.running { "🟢" } else { "🔴" },
        if ru { "Пользователей" } else { "Users" },
        if ru { "активных" } else { "active" },
        if ru { "онлайн" } else { "online" },
    );
    if expired + limited > 0 {
        t += &format!("⏳ {} {expired} · 📊 {} {limited}\n", if ru { "истекли" } else { "expired" }, if ru { "лимит" } else { "over limit" });
    }
    t += &format!(
        "📶 {}: ↓ {} ↑ {}\n",
        if ru { "Сегодня" } else { "Today" },
        human_bytes(today.1),
        human_bytes(today.0)
    );
    if ne > 0 {
        t += &format!("🖧 {}: {nc}/{ne} {}\n", if ru { "Ноды" } else { "Nodes" }, if ru { "на связи" } else { "online" });
    }
    t += &format!(
        "🖥 CPU {:.0}% · RAM {}/{} · {} {}/{}",
        sys.cpu,
        human_bytes(sys.mem_used as i64),
        human_bytes(sys.mem_total as i64),
        if ru { "диск" } else { "disk" },
        human_bytes(sys.disk_used as i64),
        human_bytes(sys.disk_total as i64)
    );
    if !xs.running && !xs.error.is_empty() {
        t += &format!("\n\n🔴 {}", html_escape(&xs.error));
    }
    let kb = vec![
        vec![btn(tr(s, "👥 Users", "👥 Пользователи"), "ul:a:0"), btn(tr(s, "➕ New user", "➕ Новый"), "un")],
        vec![btn(tr(s, "🔍 Search", "🔍 Поиск"), "us"), btn(tr(s, "🟢 Online", "🟢 Онлайн"), "ul:o:0")],
        vec![btn(tr(s, "📡 Inbounds", "📡 Подключения"), "ib"), btn(tr(s, "🖧 Nodes", "🖧 Ноды"), "nd")],
        vec![btn(tr(s, "🔄 Restart xray", "🔄 Перезапуск xray"), "xr"), btn(tr(s, "💾 Backup", "💾 Бэкап"), "bk")],
        vec![btn(tr(s, "↻ Refresh", "↻ Обновить"), "m")],
    ];
    (t, kb)
}

fn users_screen(app: &App, s: &Settings, filter: &str, page: i64, q: &str) -> Result<(String, Kb)> {
    let status = match filter {
        "e" => "active",
        "o" => "online",
        "x" => "expired",
        "l" => "limited",
        "d" => "disabled",
        _ => "",
    };
    let online = app.online_all();
    let mut page = page.max(0);
    let mut lq = ListQuery { q: q.into(), status: status.into(), sort: "new".into(), offset: page * PAGE, limit: PAGE };
    let (mut total, mut items) = app.db.list_users(&lq, &|n| online.contains_key(n))?;
    if items.is_empty() && total > 0 {
        // the list got shorter (users deleted): show the last page
        page = (total - 1) / PAGE;
        lq.offset = page * PAGE;
        (total, items) = app.db.list_users(&lq, &|n| online.contains_key(n))?;
    }
    let n = now();
    let ru = s.tg_lang == "ru";
    let title = if !q.is_empty() {
        format!("🔍 «{}»", html_escape(q))
    } else {
        match filter {
            "e" => tr(s, "🟢 Active users", "🟢 Активные"),
            "o" => tr(s, "🟢 Online now", "🟢 Онлайн"),
            "x" => tr(s, "⏳ Expired", "⏳ Истёкшие"),
            "l" => tr(s, "📊 Over the limit", "📊 Превысили лимит"),
            "d" => tr(s, "⏸ Disabled", "⏸ Отключённые"),
            _ => tr(s, "👥 All users", "👥 Все пользователи"),
        }
        .to_string()
    };
    let from = if total == 0 { 0 } else { page * PAGE + 1 };
    let to = (page * PAGE + items.len() as i64).min(total);
    let mut t = format!("<b>{title}</b>\n{from}–{to} {} {total}", if ru { "из" } else { "of" });
    if total == 0 {
        t += &format!("\n\n{}", tr(s, "Nobody here.", "Никого нет."));
    }
    let mut kb: Kb = items
        .iter()
        .map(|u| {
            let st = u.status(n);
            let lim = if u.limit_bytes > 0 { format!("/{}", human_bytes(u.limit_bytes)) } else { String::new() };
            let on = if online.contains_key(&u.name) { " •" } else { "" };
            vec![btn(format!("{} {}{on} · {}{lim}", status_icon(st), u.name, human_bytes(u.up + u.down)), format!("u:{}", u.id))]
        })
        .collect();
    if q.is_empty() {
        kb.push(
            [("a", "Все", "All"), ("o", "Онлайн", "Online"), ("x", "Истекли", "Expired"), ("l", "Лимит", "Limit")]
                .iter()
                .map(|(k, r, e)| btn(if *k == filter { format!("· {} ·", if ru { r } else { e }) } else { (if ru { r } else { e }).to_string() }, format!("ul:{k}:0")))
                .collect(),
        );
        let mut nav = vec![];
        if page > 0 {
            nav.push(btn("◀", format!("ul:{filter}:{}", page - 1)));
        }
        if (page + 1) * PAGE < total {
            nav.push(btn("▶", format!("ul:{filter}:{}", page + 1)));
        }
        if !nav.is_empty() {
            kb.push(nav);
        }
    }
    kb.push(vec![btn(tr(s, "➕ New user", "➕ Новый"), "un"), btn(tr(s, "🏠 Menu", "🏠 Меню"), "m")]);
    Ok((t, kb))
}

fn user_screen(app: &App, s: &Settings, u: &User) -> (String, Kb) {
    let n = now();
    let st = u.status(n);
    let ru = s.tg_lang == "ru";
    let used = u.up + u.down;
    let traffic = if u.limit_bytes > 0 {
        format!("{} / {} ({:.0}%)", human_bytes(used), human_bytes(u.limit_bytes), used as f64 * 100.0 / u.limit_bytes as f64)
    } else {
        format!("{} / ∞", human_bytes(used))
    };
    let expire = if u.expire_at > 0 {
        let left = (u.expire_at - n + 86399) / 86400;
        if u.expire_at > n {
            format!("{} ({} {})", date(u.expire_at), left, if ru { "дн." } else { "d left" })
        } else {
            format!("{} ({})", date(u.expire_at), if ru { "истёк" } else { "expired" })
        }
    } else if u.hold_days > 0 {
        format!("{} {}", u.hold_days, if ru { "дн. с первого подключения" } else { "days from the first connection" })
    } else {
        tr(s, "never", "бессрочно").into()
    };
    let st_name = match (st, ru) {
        ("active", false) => "active",
        ("active", true) => "активен",
        ("expired", false) => "expired",
        ("expired", true) => "истёк",
        ("limited", false) => "over the limit",
        ("limited", true) => "лимит",
        (_, false) => "disabled",
        (_, true) => "отключён",
    };
    let ips = app.online_ips(&u.name);
    let mut t = format!(
        "👤 <b>{}</b> {} {st_name}\n\n📶 {}: {traffic}\n📅 {}: {expire}\n👁 {}: {}",
        html_escape(&u.name),
        status_icon(st),
        tr(s, "Traffic", "Трафик"),
        tr(s, "Expires", "Срок"),
        tr(s, "Last seen", "Был в сети"),
        ago(s, u.last_seen)
    );
    if !ips.is_empty() {
        t += &format!("\n🟢 {}: {}", tr(s, "Online", "Онлайн"), html_escape(&ips.join(", ")));
    }
    if !u.note.is_empty() {
        t += &format!("\n📝 {}", html_escape(&u.note));
    }
    let id = u.id;
    let mut kb = vec![vec![btn(tr(s, "🔗 Subscription", "🔗 Подписка"), format!("ux:{id}:sub")), btn("📱 QR", format!("ux:{id}:qr"))]];
    // only for users who have a term / a limit: one tap must not turn "unlimited" into "limited"
    let mut add = vec![];
    if u.expire_at > 0 || u.hold_days > 0 {
        add.push(btn(tr(s, "+30 days", "+30 дней"), format!("ux:{id}:d30")));
    }
    if u.limit_bytes > 0 {
        add.push(btn("+10 GB", format!("ux:{id}:g10")));
        add.push(btn("+50 GB", format!("ux:{id}:g50")));
    }
    if !add.is_empty() {
        kb.push(add);
    }
    kb.extend([
        vec![
            btn(tr(s, "♻ Reset traffic", "♻ Сброс трафика"), format!("ux:{id}:rst")),
            if u.enabled { btn(tr(s, "⏸ Disable", "⏸ Отключить"), format!("ux:{id}:off")) } else { btn(tr(s, "▶ Enable", "▶ Включить"), format!("ux:{id}:on")) },
        ],
        vec![btn(tr(s, "🔑 New keys", "🔑 Новые ключи"), format!("ux:{id}:rvq")), btn(tr(s, "🗑 Delete", "🗑 Удалить"), format!("ux:{id}:delq"))],
        vec![btn(tr(s, "◀ Users", "◀ Пользователи"), "ul:a:0"), btn(tr(s, "🏠 Menu", "🏠 Меню"), "m")],
    ]);
    (t, kb)
}

fn inbounds_screen(app: &App, s: &Settings) -> Result<(String, Kb)> {
    let counts = app.db.inbound_user_counts();
    let hosts = app.db.nodes()?.into_iter().map(|n| (n.id, n.name)).collect::<HashMap<_, _>>();
    let mut t = format!("<b>{}</b>\n", tr(s, "📡 Inbounds", "📡 Подключения"));
    let mut kb: Kb = vec![];
    for ib in app.db.inbounds()? {
        let name = if ib.remark.is_empty() { ib.tag.clone() } else { ib.remark.clone() };
        let srv = if ib.node_id == 0 { String::new() } else { format!(" · 🖧 {}", html_escape(hosts.get(&ib.node_id).map(String::as_str).unwrap_or("?"))) };
        t += &format!(
            "\n{} <b>{}</b> · {} :{}{srv}\n    👥 {} · ↓ {} ↑ {}",
            if ib.enabled { "🟢" } else { "⏸" },
            html_escape(&name),
            ib.protocol,
            ib.port,
            counts.get(&ib.id).unwrap_or(&0),
            human_bytes(ib.down),
            human_bytes(ib.up)
        );
        kb.push(vec![btn(
            format!("{} {name}", if ib.enabled { tr(s, "⏸ Disable", "⏸ Выкл.") } else { tr(s, "▶ Enable", "▶ Вкл.") }),
            format!("ibt:{}", ib.id),
        )]);
    }
    kb.push(vec![btn(tr(s, "🏠 Menu", "🏠 Меню"), "m")]);
    Ok((t, kb))
}

fn nodes_screen(app: &App, s: &Settings) -> Result<(String, Kb)> {
    let nodes = app.db.nodes()?;
    let mut t = format!("<b>{}</b>\n", tr(s, "🖧 Nodes", "🖧 Ноды"));
    if nodes.is_empty() {
        t += tr(s, "\nNo nodes. Add them in the panel → Nodes.", "\nНод нет. Добавьте их в панели → Ноды.");
    }
    let st = app.node_state.read().unwrap().clone();
    let mut kb: Kb = vec![];
    for n in &nodes {
        let x = st.get(&n.id).cloned().unwrap_or_default();
        let icon = if !n.enabled { "⏸" } else if x.connected { "🟢" } else { "🔴" };
        t += &format!("\n{icon} <b>{}</b> · {}", html_escape(&n.name), html_escape(&n.host));
        if x.connected {
            t += &format!("\n    👥 {} · ↓ {}/s", x.users_online, human_bytes(x.speed_down));
        } else if !x.error.is_empty() && n.enabled {
            t += &format!("\n    {}", html_escape(&x.error));
        }
        if n.enabled {
            kb.push(vec![btn(format!("🔄 {}", n.name), format!("nds:{}", n.id))]);
        }
    }
    kb.push(vec![btn(tr(s, "🏠 Menu", "🏠 Меню"), "m")]);
    Ok((t, kb))
}

// ---------------------------------------------------------------- actions

#[derive(Clone)]
enum Wizard {
    Name,
    Limit(String),
    Days(String, i64),
    Search,
}

#[derive(Default)]
struct Bot {
    offset: i64,
    wizard: HashMap<i64, Wizard>,
    /// strangers already told their ID (once per run)
    told: HashSet<i64>,
}

fn all_inbounds(app: &App) -> Vec<i64> {
    app.db.inbounds().map(|v| v.into_iter().map(|i| i.id).collect()).unwrap_or_default()
}

async fn create_user(app: &App, name: &str, limit_gb: i64, days: i64) -> Result<User> {
    let mut u = User {
        name: name.to_string(),
        uuid: uuid(),
        secret: rand_str(20),
        sub_token: rand_str(24),
        enabled: true,
        limit_bytes: limit_gb.max(0) * GB,
        expire_at: if days > 0 { now() + days * 86400 } else { 0 },
        inbounds: all_inbounds(app),
        ..Default::default()
    };
    u.id = app.db.insert_user(&u)?;
    app.sync().await?;
    log!("telegram: created user {name}");
    Ok(u)
}

async fn user_action(app: &App, s: &Settings, chat: i64, msg: i64, id: i64, act: &str) -> Result<Option<String>> {
    let Some(mut u) = app.db.user(id)? else {
        return Ok(Some(tr(s, "User not found", "Пользователь не найден").into()));
    };
    let mut note = None;
    match act {
        "sub" => {
            let url = s.sub_url(&u.sub_token);
            send(app, s, chat, &format!("🔗 <b>{}</b>\n<code>{}</code>", html_escape(&u.name), html_escape(&url))).await?;
            return Ok(None);
        }
        "qr" => {
            let url = s.sub_url(&u.sub_token);
            let png = crate::png::qr_png(&url, 8).ok_or("QR")?;
            upload(app, s, "sendPhoto", "photo", chat, "qr.png", png, &format!("📱 <b>{}</b>\n<code>{}</code>", html_escape(&u.name), html_escape(&url))).await?;
            return Ok(None);
        }
        "d30" if u.expire_at > 0 => {
            u.expire_at = u.expire_at.max(now()) + 30 * 86400;
            note = Some(tr(s, "+30 days", "+30 дней"));
        }
        "d30" if u.hold_days > 0 => {
            u.hold_days += 30;
            note = Some(tr(s, "+30 days", "+30 дней"));
        }
        "g10" | "g50" if u.limit_bytes > 0 => {
            u.limit_bytes += if act == "g10" { 10 } else { 50 } * GB;
            note = Some(if act == "g10" { "+10 GB" } else { "+50 GB" });
        }
        "d30" | "g10" | "g50" => return Ok(Some(tr(s, "Unlimited already", "И так без ограничений").into())),
        "rst" => {
            u.up = 0;
            u.down = 0;
            note = Some(tr(s, "Traffic reset", "Трафик сброшен"));
        }
        "on" | "off" => u.enabled = act == "on",
        "rvq" => {
            let kb = vec![vec![btn(tr(s, "🔑 Yes, new keys", "🔑 Да, новые ключи"), format!("ux:{id}:rv")), btn(tr(s, "Cancel", "Отмена"), format!("u:{id}"))]];
            let t = tr(s, "Issue new keys? The old links and subscription will stop working.", "Выдать новые ключи? Старые ссылки и подписка перестанут работать.");
            show(app, s, chat, Some(msg), t, &kb).await?;
            return Ok(None);
        }
        "rv" => {
            u.uuid = uuid();
            u.secret = rand_str(20);
            u.sub_token = rand_str(24);
            note = Some(tr(s, "New keys issued", "Ключи перевыпущены"));
        }
        "delq" => {
            let kb = vec![vec![btn(tr(s, "🗑 Yes, delete", "🗑 Да, удалить"), format!("ux:{id}:del")), btn(tr(s, "Cancel", "Отмена"), format!("u:{id}"))]];
            let t = format!("{} <b>{}</b>?", tr(s, "Delete", "Удалить"), html_escape(&u.name));
            show(app, s, chat, Some(msg), &t, &kb).await?;
            return Ok(None);
        }
        "del" => {
            app.db.delete_user(id)?;
            app.sync().await?;
            log!("telegram: deleted user {}", u.name);
            let (t, kb) = users_screen(app, s, "a", 0, "")?;
            show(app, s, chat, Some(msg), &t, &kb).await?;
            return Ok(Some(tr(s, "Deleted", "Удалён").into()));
        }
        _ => return Ok(None),
    }
    app.db.update_user(&u)?;
    app.sync().await?;
    let u = app.db.user(id)?.unwrap_or(u);
    let (t, kb) = user_screen(app, s, &u);
    show(app, s, chat, Some(msg), &t, &kb).await?;
    Ok(note.map(str::to_string))
}

async fn on_callback(app: &App, s: &Settings, bot: &Mutex<Bot>, chat: i64, msg: i64, data: &str) -> Result<Option<String>> {
    let p: Vec<&str> = data.split(':').collect();
    let num = |i: usize| p.get(i).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
    match p[0] {
        "m" => {
            let (t, kb) = main_screen(app, s);
            show(app, s, chat, Some(msg), &t, &kb).await?;
        }
        "ul" => {
            let (t, kb) = users_screen(app, s, p.get(1).copied().unwrap_or("a"), num(2), "")?;
            show(app, s, chat, Some(msg), &t, &kb).await?;
        }
        "u" => match app.db.user(num(1))? {
            Some(u) => {
                let (t, kb) = user_screen(app, s, &u);
                show(app, s, chat, Some(msg), &t, &kb).await?;
            }
            None => return Ok(Some(tr(s, "User not found", "Пользователь не найден").into())),
        },
        "ux" => return user_action(app, s, chat, msg, num(1), p.get(2).copied().unwrap_or("")).await,
        "un" => {
            bot.lock().unwrap().wizard.insert(chat, Wizard::Name);
            call(app, s, "sendMessage", json!({
                "chat_id": chat,
                "text": tr(s, "Send a name for the new user (letters, digits, _ - . @):", "Пришлите имя нового пользователя (буквы, цифры, _ - . @):"),
                "reply_markup": {"force_reply": true, "input_field_placeholder": "user-name"}
            }), 20).await?;
        }
        "us" => {
            bot.lock().unwrap().wizard.insert(chat, Wizard::Search);
            call(app, s, "sendMessage", json!({
                "chat_id": chat,
                "text": tr(s, "Send part of a name, note or UUID:", "Пришлите часть имени, заметки или UUID:"),
                "reply_markup": {"force_reply": true}
            }), 20).await?;
        }
        "wl" => {
            let w = bot.lock().unwrap().wizard.get(&chat).cloned();
            if let Some(Wizard::Limit(name)) = w {
                bot.lock().unwrap().wizard.insert(chat, Wizard::Days(name.clone(), num(1)));
                let kb = vec![
                    vec![btn(tr(s, "7 days", "7 дней"), "wd:7"), btn(tr(s, "30 days", "30 дней"), "wd:30"), btn(tr(s, "90 days", "90 дней"), "wd:90")],
                    vec![btn(tr(s, "365 days", "365 дней"), "wd:365"), btn(tr(s, "∞ Unlimited", "∞ Бессрочно"), "wd:0")],
                ];
                let t = format!("👤 <b>{}</b> · {}\n{}", html_escape(&name), lim_text(s, num(1)), tr(s, "How long?", "На какой срок?"));
                show(app, s, chat, Some(msg), &t, &kb).await?;
            }
        }
        "wd" => {
            let w = bot.lock().unwrap().wizard.remove(&chat);
            if let Some(Wizard::Days(name, gb)) = w {
                let u = create_user(app, &name, gb, num(1)).await?;
                let (t, kb) = user_screen(app, s, &u);
                show(app, s, chat, Some(msg), &t, &kb).await?;
                send(app, s, chat, &format!("🔗 <code>{}</code>", html_escape(&s.sub_url(&u.sub_token)))).await?;
                return Ok(Some(tr(s, "User created", "Пользователь создан").into()));
            }
        }
        "ib" => {
            let (t, kb) = inbounds_screen(app, s)?;
            show(app, s, chat, Some(msg), &t, &kb).await?;
        }
        "ibt" => {
            let Some(mut ib) = app.db.inbound(num(1))? else { return Ok(None) };
            let old = ib.clone();
            ib.enabled = !ib.enabled;
            app.db.update_inbound(&ib)?;
            let res = if ib.node_id != 0 {
                crate::nodes::push_now(app, ib.node_id).await.map(|_| ())
            } else {
                app.apply_all().await
            };
            if let Err(e) = res {
                let _ = app.db.update_inbound(&old);
                let _ = app.apply_all().await;
                return Ok(Some(e.0));
            }
            let (t, kb) = inbounds_screen(app, s)?;
            show(app, s, chat, Some(msg), &t, &kb).await?;
        }
        "nd" => {
            let (t, kb) = nodes_screen(app, s)?;
            show(app, s, chat, Some(msg), &t, &kb).await?;
        }
        "nds" => {
            let r = crate::nodes::push_now(app, num(1)).await;
            app.nodes_notify.notify_one();
            return Ok(Some(match r {
                Ok(None) => tr(s, "Config sent", "Конфиг отправлен").to_string(),
                Ok(Some(w)) => w,
                Err(e) => e.0,
            }));
        }
        "xr" => {
            let kb = vec![vec![btn(tr(s, "🔄 Yes, restart", "🔄 Да, перезапустить"), "xry"), btn(tr(s, "Cancel", "Отмена"), "m")]];
            show(app, s, chat, Some(msg), tr(s, "Restart xray? Connections drop for a second.", "Перезапустить xray? Соединения прервутся на секунду."), &kb).await?;
        }
        "xry" => {
            let r = app.apply_all().await;
            let (t, kb) = main_screen(app, s);
            show(app, s, chat, Some(msg), &t, &kb).await?;
            return Ok(Some(match r {
                Ok(()) => tr(s, "xray restarted", "xray перезапущен").to_string(),
                Err(e) => e.0,
            }));
        }
        "bk" => {
            let path = app.data_dir.join(format!("tg-backup-{}.db", rand_str(8)));
            let res = app.db.backup_to(&path);
            let data = std::fs::read(&path);
            let _ = std::fs::remove_file(&path);
            res?;
            let (y, m, d) = civil_from_days(now() / 86400);
            let file = format!("cathode-{y}{m:02}{d:02}.db");
            upload(app, s, "sendDocument", "document", chat, &file, data?, tr(s, "💾 Database backup. Keep it private: it holds every key.", "💾 Бэкап базы. Храните в секрете: в нём все ключи.")).await?;
        }
        _ => {}
    }
    Ok(None)
}

fn lim_text(s: &Settings, gb: i64) -> String {
    if gb > 0 {
        format!("{gb} GB")
    } else {
        tr(s, "no traffic limit", "без лимита").into()
    }
}

async fn on_text(app: &App, s: &Settings, bot: &Mutex<Bot>, chat: i64, text: &str) -> Result<()> {
    let text = text.trim();
    let w = bot.lock().unwrap().wizard.get(&chat).cloned();
    if !text.starts_with('/') {
        match w {
            Some(Wizard::Name) => {
                if !valid_name(text) {
                    return send(app, s, chat, tr(s, "This name doesn't fit: letters, digits and _ - . @, up to 64. Try again:", "Имя не подходит: буквы, цифры и _ - . @, до 64 символов. Ещё раз:")).await;
                }
                if app.db.name_exists(text, 0) {
                    return send(app, s, chat, tr(s, "This name is taken. Another one:", "Такое имя уже есть. Другое:")).await;
                }
                bot.lock().unwrap().wizard.insert(chat, Wizard::Limit(text.to_string()));
                let kb = vec![
                    vec![btn("10 GB", "wl:10"), btn("50 GB", "wl:50"), btn("100 GB", "wl:100")],
                    vec![btn("300 GB", "wl:300"), btn(tr(s, "∞ No limit", "∞ Без лимита"), "wl:0")],
                ];
                let t = format!("👤 <b>{}</b>\n{}", html_escape(text), tr(s, "Traffic limit?", "Лимит трафика?"));
                return show(app, s, chat, None, &t, &kb).await;
            }
            Some(Wizard::Search) | None => {
                bot.lock().unwrap().wizard.remove(&chat);
                let (t, kb) = users_screen(app, s, "a", 0, text)?;
                return show(app, s, chat, None, &t, &kb).await;
            }
            _ => {}
        }
    }
    bot.lock().unwrap().wizard.remove(&chat);
    let (cmd, arg) = text.split_once(' ').unwrap_or((text, ""));
    let cmd = cmd.split('@').next().unwrap_or(cmd);
    match cmd {
        "/users" => {
            let (t, kb) = users_screen(app, s, "a", 0, "")?;
            show(app, s, chat, None, &t, &kb).await
        }
        "/online" => {
            let (t, kb) = users_screen(app, s, "o", 0, "")?;
            show(app, s, chat, None, &t, &kb).await
        }
        "/new" => on_callback(app, s, bot, chat, 0, "un").await.map(|_| ()),
        "/find" if !arg.is_empty() => {
            let (t, kb) = users_screen(app, s, "a", 0, arg.trim())?;
            show(app, s, chat, None, &t, &kb).await
        }
        "/find" => on_callback(app, s, bot, chat, 0, "us").await.map(|_| ()),
        _ => {
            let (t, kb) = main_screen(app, s);
            show(app, s, chat, None, &t, &kb).await
        }
    }
}

async fn on_update(app: &App, s: &Settings, bot: &Mutex<Bot>, u: &Value) -> Result<()> {
    let admins = s.tg_admin_ids();
    if let Some(cb) = u.get("callback_query") {
        let from = cb["from"]["id"].as_i64().unwrap_or(0);
        let id = cb["id"].as_str().unwrap_or("").to_string();
        if !admins.contains(&from) {
            let _ = call(app, s, "answerCallbackQuery", json!({"callback_query_id": id, "text": "⛔"}), 10).await;
            return Ok(());
        }
        let chat = cb["message"]["chat"]["id"].as_i64().unwrap_or(from);
        // private chats only: links and backups must not land in a group
        if chat != from {
            let _ = call(app, s, "answerCallbackQuery", json!({"callback_query_id": id, "text": "⛔"}), 10).await;
            return Ok(());
        }
        let msg = cb["message"]["message_id"].as_i64().unwrap_or(0);
        let data = cb["data"].as_str().unwrap_or("");
        let note = match on_callback(app, s, bot, chat, msg, data).await {
            Ok(n) => n,
            Err(e) => Some(e.0),
        };
        let mut a = json!({"callback_query_id": id});
        if let Some(n) = note {
            a["text"] = n.chars().take(190).collect::<String>().into();
        }
        let _ = call(app, s, "answerCallbackQuery", a, 10).await;
        return Ok(());
    }
    if let Some(m) = u.get("message") {
        let from = m["from"]["id"].as_i64().unwrap_or(0);
        let chat = m["chat"]["id"].as_i64().unwrap_or(0);
        let private = m["chat"]["type"].as_str() == Some("private");
        if !private {
            return Ok(());
        }
        if !admins.contains(&from) {
            // tell a stranger their ID once, so the owner can add it in the panel
            if bot.lock().unwrap().told.insert(from) {
                let t = format!("⛔ {}\nID: <code>{from}</code>", tr(s, "Access denied. To manage the panel, add this ID in Cathode → Settings → Telegram.", "Нет доступа. Чтобы управлять панелью, добавьте этот ID в Cathode → Настройки → Telegram."));
                let _ = send(app, s, chat, &t).await;
            }
            return Ok(());
        }
        if let Some(text) = m["text"].as_str() {
            if let Err(e) = on_text(app, s, bot, chat, text).await {
                let _ = send(app, s, chat, &format!("⚠️ {}", html_escape(&e.0))).await;
            }
        }
    }
    Ok(())
}

/// Long polling for commands and button presses.
async fn poll_loop(app: Arc<App>) {
    let bot = Mutex::new(Bot::default());
    let mut token = (String::new(), String::new());
    let mut fails = 0u32;
    loop {
        let s = app.settings();
        // poll even with no admins yet: the owner messages the bot to learn their ID
        if s.tg_token.is_empty() {
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        }
        if (&s.tg_token, &s.tg_lang) != (&token.0, &token.1) {
            if s.tg_token != token.0 {
                bot.lock().unwrap().offset = 0;
            }
            token = (s.tg_token.clone(), s.tg_lang.clone());
            let cmds = json!({"commands": [
                {"command": "menu", "description": tr(&s, "Status and menu", "Статус и меню")},
                {"command": "users", "description": tr(&s, "Users", "Пользователи")},
                {"command": "online", "description": tr(&s, "Online now", "Сейчас онлайн")},
                {"command": "new", "description": tr(&s, "New user", "Новый пользователь")},
                {"command": "find", "description": tr(&s, "Find a user", "Найти пользователя")},
            ]});
            match call(&app, &s, "setMyCommands", cmds, 20).await {
                Ok(_) => log!("telegram bot started"),
                Err(e) => log!("telegram: {e}"),
            }
        }
        let offset = bot.lock().unwrap().offset;
        let body = json!({"offset": offset, "timeout": 25, "allowed_updates": ["message", "callback_query"]});
        match call(&app, &s, "getUpdates", body, 40).await {
            Ok(Value::Array(list)) => {
                fails = 0;
                // the settings may have changed during the long poll
                let s = app.settings();
                for u in &list {
                    let id = u["update_id"].as_i64().unwrap_or(0);
                    bot.lock().unwrap().offset = id + 1;
                    if let Err(e) = on_update(&app, &s, &bot, u).await {
                        log!("telegram: {e}");
                    }
                }
            }
            Ok(_) => {}
            Err(e) => {
                fails += 1;
                if fails == 1 || fails % 30 == 0 {
                    log!("telegram: {e}");
                }
                tokio::time::sleep(Duration::from_secs((2 * fails as u64).min(60))).await;
            }
        }
    }
}

/// Notifications: xray/node down and back, users running out, failed logins, daily report.
async fn notify_loop(app: Arc<App>, mut events: tokio::sync::mpsc::UnboundedReceiver<String>) {
    let mut down_xray = 0u32;
    let mut node_down: HashMap<i64, u32> = HashMap::new();
    let mut statuses: Option<HashMap<i64, &'static str>> = None;
    let mut login_seen: HashMap<String, i64> = HashMap::new();
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    loop {
        tokio::select! {
            ev = events.recv() => {
                let Some(ev) = ev else { return };
                let s = app.settings();
                if let Some(ip) = ev.strip_prefix("login-fail:") {
                    if !s.tg_notify_logins || now() - login_seen.get(ip).copied().unwrap_or(0) < 600 {
                        continue;
                    }
                    login_seen.insert(ip.to_string(), now());
                    login_seen.retain(|_, t| now() - *t < 3600);
                    let t = format!("⚠️ {} <code>{}</code>", tr(&s, "Failed panel login from", "Неудачный вход в панель с"), html_escape(ip));
                    let _ = broadcast(&app, &t).await;
                }
                continue;
            }
            _ = tick.tick() => {}
        }
        let s = app.settings();
        if s.tg_token.is_empty() {
            continue;
        }
        let mut out: Vec<String> = vec![];
        if s.tg_notify_down {
            // xray: two checks in a row, so a restart doesn't trigger it
            let xs = app.xray.status();
            if !xs.running {
                down_xray += 1;
                if down_xray == 2 {
                    out.push(format!("🔴 {} {}", tr(&s, "xray is down:", "xray не работает:"), html_escape(&xs.error)));
                }
            } else {
                if down_xray >= 2 {
                    out.push(tr(&s, "🟢 xray is running again", "🟢 xray снова работает").into());
                }
                down_xray = 0;
            }
            let st = app.node_state.read().unwrap().clone();
            for n in app.db.nodes().unwrap_or_default().into_iter().filter(|n| n.enabled) {
                let Some(x) = st.get(&n.id) else { continue };
                let c = node_down.entry(n.id).or_default();
                if !x.connected {
                    *c += 1;
                    if *c == 2 {
                        out.push(format!("🔴 {} <b>{}</b>: {}", tr(&s, "Node is down", "Нода недоступна"), html_escape(&n.name), html_escape(&x.error)));
                    }
                } else {
                    if *c >= 2 {
                        out.push(format!("🟢 {} <b>{}</b>", tr(&s, "Node is back", "Нода снова на связи"), html_escape(&n.name)));
                    }
                    *c = 0;
                }
            }
        }
        if s.tg_notify_users {
            let n = now();
            let cur: HashMap<i64, (&'static str, String)> = app
                .db
                .list_users(&ListQuery { q: String::new(), status: String::new(), sort: "new".into(), offset: 0, limit: 100_000 }, &|_| false)
                .map(|(_, v)| v.into_iter().map(|u| (u.id, (u.status(n), u.name))).collect())
                .unwrap_or_default();
            if let Some(prev) = &statuses {
                for (id, (st, name)) in &cur {
                    if prev.get(id) == Some(&"active") && (*st == "expired" || *st == "limited") {
                        let what = if *st == "expired" { tr(&s, "subscription expired", "срок подписки истёк") } else { tr(&s, "traffic limit reached", "исчерпан лимит трафика") };
                        out.push(format!("{} <b>{}</b>: {what}", status_icon(st), html_escape(name)));
                    }
                }
            }
            statuses = Some(cur.into_iter().map(|(k, v)| (k, v.0)).collect());
        }
        if s.tg_report {
            let n = now();
            let hour = (n % 86400) / 3600;
            let day = n / 86400;
            let last: i64 = app.db.get("tg_last_report").and_then(|v| v.parse().ok()).unwrap_or(0);
            if hour == s.tg_report_hour && last != day {
                let _ = app.db.set("tg_last_report", &day.to_string());
                out.push(report(&app, &s));
            }
        }
        for t in out {
            if let Err(e) = broadcast(&app, &t).await {
                log!("telegram: {e}");
            }
        }
    }
}

fn report(app: &App, s: &Settings) -> String {
    let n = now();
    let (total, active, _d, expired, limited) = app.db.user_counts(n);
    let y = app.db.traffic_days(2).into_iter().find(|x| x.0 == n / 86400 - 1).unwrap_or((0, 0, 0));
    let mut soon = vec![];
    if let Ok((_, list)) = app.db.list_users(&ListQuery { q: String::new(), status: "active".into(), sort: "expire".into(), offset: 0, limit: 100_000 }, &|_| false) {
        for u in list {
            if u.expire_at > n && u.expire_at - n < 3 * 86400 {
                soon.push(format!("{} ({})", html_escape(&u.name), date(u.expire_at)));
            }
        }
    }
    let mut t = format!(
        "📊 <b>{}</b>\n\n👥 {total} · 🟢 {active} · ⏳ {expired} · 📊 {limited}\n📶 {}: ↓ {} ↑ {}",
        tr(s, "Daily report", "Отчёт за сутки"),
        tr(s, "Yesterday", "Вчера"),
        human_bytes(y.2),
        human_bytes(y.1)
    );
    if !soon.is_empty() {
        t += &format!("\n\n⏰ {}:\n{}", tr(s, "Expiring within 3 days", "Истекают в ближайшие 3 дня"), soon.join("\n"));
    }
    t
}

pub fn start(app: Arc<App>) {
    let rx = app.tg_rx.lock().unwrap().take();
    tokio::spawn(poll_loop(app.clone()));
    if let Some(rx) = rx {
        tokio::spawn(notify_loop(app, rx));
    }
}
