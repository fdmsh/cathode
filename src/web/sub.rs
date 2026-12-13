//! Subscriptions: base64 for client apps, an HTML page with a QR code for browsers.

use crate::app::App;
use crate::links;
use crate::util::{b64, html_escape, human_bytes, now, pct};
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use std::sync::Arc;

const CLIENT_UA: &[&str] = &[
    "v2ray", "xray", "hiddify", "happ", "streisand", "sing-box", "singbox", "clash", "mihomo", "stash",
    "shadowrocket", "foxray", "nekobox", "nekoray", "karing", "v2box", "throne", "incy", "okhttp", "dart",
];

pub async fn handler(
    State(app): State<Arc<App>>,
    Path(token): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    h: HeaderMap,
) -> Response {
    let Ok(Some(u)) = app.db.user_by_token(&token) else {
        return (StatusCode::NOT_FOUND, "404 page not found").into_response();
    };
    let s = app.settings();
    let inbounds = app.db.inbounds().unwrap_or_default();
    let mut list = links::user_links(&inbounds, &u, &s.server_host, &app.node_hosts());
    // servers from third-party subscriptions: the panel can't meter or cut them off,
    // so they are only given to users who are currently active
    if u.status(now()) == "active" {
        list.extend(app.ext_user_links().iter().cloned());
    }
    let ua = h
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    let is_client = CLIENT_UA.iter().any(|c| ua.contains(c));
    let format = q.get("format").cloned().unwrap_or_else(|| {
        if ua.starts_with("mozilla") && !is_client {
            "html".into()
        } else {
            "b64".into()
        }
    });

    let n = now();
    let sub_url = s.sub_url(&u.sub_token);
    if format == "html" {
        let ru = h
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok())
            .map(|l| l.to_lowercase().starts_with("ru") || l.contains("ru-ru") || l.contains(",ru"))
            .unwrap_or(false);
        let html = page(&s.sub_title, &u, &list, &sub_url, n, ru);
        let mut r = html.into_response();
        r.headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
        r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return r;
    }

    let body_text = list.iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>().join("\n");
    let body = if format == "raw" || format == "links" { body_text } else { b64(body_text.as_bytes()) };
    let mut r = body.into_response();
    let hm = r.headers_mut();
    let set = |hm: &mut HeaderMap, k: &'static str, v: String| {
        if let Ok(v) = HeaderValue::from_str(&v) {
            hm.insert(k, v);
        }
    };
    hm.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
    hm.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    set(
        hm,
        "subscription-userinfo",
        format!("upload={}; download={}; total={}; expire={}", u.up, u.down, u.limit_bytes, u.expire_at),
    );
    set(hm, "profile-title", format!("base64:{}", b64(s.sub_title.as_bytes())));
    set(hm, "profile-update-interval", s.sub_update_hours.to_string());
    set(hm, "profile-web-page-url", sub_url.clone());
    set(hm, "content-disposition", format!("attachment; filename=\"{}\"", pct(&s.sub_title)));
    if !s.sub_support_url.is_empty() {
        set(hm, "support-url", s.sub_support_url.clone());
    }
    r
}

fn fmt_date(ts: i64) -> String {
    let (y, m, d) = crate::util::civil_from_days(ts.div_euclid(86400));
    format!("{d:02}.{m:02}.{y}")
}

fn page(title: &str, u: &crate::db::User, list: &[(String, String)], sub_url: &str, n: i64, ru: bool) -> String {
    let t = |r: &'static str, e: &'static str| if ru { r } else { e };
    let status = match u.status(n) {
        "active" => (t("Активна", "Active"), "ok"),
        "expired" => (t("Срок истёк", "Expired"), "bad"),
        "limited" => (t("Трафик исчерпан", "Data limit reached"), "bad"),
        _ => (t("Отключена", "Disabled"), "bad"),
    };
    let used = u.up + u.down;
    let traffic = if u.limit_bytes > 0 {
        format!("{} / {}", human_bytes(used), human_bytes(u.limit_bytes))
    } else {
        format!("{} / ∞", human_bytes(used))
    };
    let pctv = if u.limit_bytes > 0 { (used as f64 * 100.0 / u.limit_bytes as f64).min(100.0) } else { 0.0 };
    let expire = if u.expire_at > 0 {
        let days = ((u.expire_at - n) as f64 / 86400.0).ceil().max(0.0) as i64;
        format!("{} ({} {})", fmt_date(u.expire_at), days, t("дн.", "days"))
    } else if u.hold_days > 0 {
        format!("{} {} {}", u.hold_days, t("дн. с первого подключения", "days from first use"), "")
    } else {
        t("бессрочно", "never").to_string()
    };
    let qr = crate::web::api::qr_svg(sub_url).unwrap_or_default();
    let esc_sub = html_escape(sub_url);
    let enc = pct(sub_url);
    let apps = [
        ("Hiddify", format!("hiddify://import/{sub_url}#{}", pct(title))),
        ("Happ", format!("happ://add/{sub_url}")),
        ("v2RayTun", format!("v2raytun://import/{sub_url}")),
        ("Streisand", format!("streisand://import/{sub_url}#{}", pct(title))),
        ("sing-box", format!("sing-box://import-remote-profile?url={enc}#{}", pct(title))),
    ];
    let mut app_btns = String::new();
    for (name, href) in &apps {
        app_btns.push_str(&format!("<a class=\"btn\" href=\"{}\">{name}</a>", html_escape(href)));
    }
    let mut link_rows = String::new();
    for (name, l) in list {
        link_rows.push_str(&format!(
            "<div class=\"ln\"><span>{}</span><button onclick=\"cp(this)\" data-v=\"{}\">{}</button></div>",
            html_escape(name),
            html_escape(l),
            t("Копировать", "Copy")
        ));
    }
    format!(
        r#"<!DOCTYPE html><html lang="{lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="robots" content="noindex"><title>{title}</title>
<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect width='32' height='32' rx='8' fill='black'/%3E%3Ccircle cx='12.7' cy='6.1' r='1.3' fill='white'/%3E%3Ccircle cx='16.0' cy='6.1' r='1.3' fill='white'/%3E%3Ccircle cx='19.3' cy='6.1' r='1.3' fill='white'/%3E%3Ccircle cx='9.4' cy='9.4' r='1.3' fill='white'/%3E%3Ccircle cx='6.1' cy='12.7' r='1.3' fill='white'/%3E%3Ccircle cx='6.1' cy='16.0' r='1.3' fill='white'/%3E%3Ccircle cx='16.0' cy='16.0' r='1.3' fill='white'/%3E%3Ccircle cx='19.3' cy='16.0' r='1.3' fill='%23ff3b30'/%3E%3Ccircle cx='22.6' cy='16.0' r='1.3' fill='%23ff3b30'/%3E%3Ccircle cx='25.9' cy='16.0' r='1.3' fill='%23ff3b30'/%3E%3Ccircle cx='6.1' cy='19.3' r='1.3' fill='white'/%3E%3Ccircle cx='9.4' cy='22.6' r='1.3' fill='white'/%3E%3Ccircle cx='12.7' cy='25.9' r='1.3' fill='white'/%3E%3Ccircle cx='16.0' cy='25.9' r='1.3' fill='white'/%3E%3Ccircle cx='19.3' cy='25.9' r='1.3' fill='white'/%3E%3C/svg%3E">
<style>
@font-face{{font-family:Dot;src:url(data:font/woff2;base64,{font}) format("woff2");font-display:swap}}
:root{{color-scheme:dark;--bg:#000;--tx:#fff;--mut:#8a8a8a;--ln:#1f1f1f;--ln2:#2e2e2e;--ac:#fff;--acfg:#000;--red:#ff3b30}}
@media(prefers-color-scheme:light){{:root{{color-scheme:light;--bg:#fff;--tx:#000;--mut:#707070;--ln:#e8e8e8;--ln2:#d2d2d2;--ac:#000;--acfg:#fff;--red:#d71921}}}}
*{{box-sizing:border-box}}body{{margin:0;font:15px/1.5 system-ui,-apple-system,Segoe UI,Roboto,sans-serif;background:var(--bg);color:var(--tx);-webkit-font-smoothing:antialiased}}
.w{{max-width:520px;margin:0 auto;padding:28px 16px 40px}}
h1{{font:32px/1.1 Dot,ui-monospace,monospace;text-transform:uppercase;letter-spacing:.02em;margin:4px 0 22px;overflow-wrap:anywhere}}
.lbl{{font:500 11px/1.4 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;text-transform:uppercase;letter-spacing:.14em;color:var(--mut);margin:0 0 10px}}
.c{{border:1px solid var(--ln);border-radius:20px;padding:18px;margin-bottom:14px}}
.row{{display:flex;justify-content:space-between;padding:6px 0;gap:12px}}.row span:first-child{{color:var(--mut)}}
.st{{font:600 11px/1.5 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;text-transform:uppercase;letter-spacing:.06em;padding:2px 9px;border-radius:999px;border:1px solid var(--ac)}}
.st.ok{{background:var(--ac);color:var(--acfg)}}.st.bad{{background:var(--red);border-color:var(--red);color:#fff}}
.bar{{height:6px;margin:8px 0 4px;background:radial-gradient(circle,var(--ln2) 1.6px,transparent 2px) 0 50%/7px 6px repeat-x;overflow:hidden}}
.bar i{{display:block;height:100%;background:radial-gradient(circle,var(--tx) 1.6px,transparent 2px) 0 50%/7px 6px repeat-x}}
.qr{{display:flex;justify-content:center}}.qr svg{{width:220px;height:220px;border-radius:14px;background:#fff;padding:6px}}
.btn,button{{display:inline-flex;align-items:center;justify-content:center;height:38px;padding:0 16px;border:1px solid var(--ln2);border-radius:999px;background:transparent;color:var(--tx);font:inherit;font-weight:600;text-decoration:none;cursor:pointer;margin:6px 6px 0 0}}
.btn:hover,button:hover{{border-color:var(--tx)}}
.full{{width:100%;margin:14px 0 0;background:var(--ac);border-color:var(--ac);color:var(--acfg)}}.apps{{display:flex;flex-wrap:wrap}}
.ln{{display:flex;align-items:center;justify-content:space-between;gap:8px;padding:8px 0;border-top:1px solid var(--ln)}}.ln:first-of-type{{border-top:0}}
.ln span{{overflow-wrap:anywhere}}.ln button{{height:30px;padding:0 12px;font-size:13px;margin:0;flex:none}}.mut{{color:var(--mut);font-size:13px}}
</style></head><body><div class="w">
<h1>{title}</h1>
<div class="c">
<div class="row"><span>{l_user}</span><b>{name}</b></div>
<div class="row"><span>{l_status}</span><span class="st {scls}">{stxt}</span></div>
<div class="row"><span>{l_traffic}</span><span>{traffic}</span></div>
<div class="bar"><i style="width:{pctv:.1}%"></i></div>
<div class="row"><span>{l_expire}</span><span>{expire}</span></div>
</div>
<div class="c"><div class="qr">{qr}</div>
<button class="full" onclick="cp(this)" data-v="{esc_sub}">{l_copy}</button>
<p class="mut">{l_hint}</p></div>
<div class="c"><p class="lbl">{l_apps}</p><div class="apps">{app_btns}</div></div>
<div class="c"><p class="lbl">{l_links}</p>{link_rows}</div>
</div>
<script>function cp(b){{navigator.clipboard.writeText(b.dataset.v).then(()=>{{const t=b.textContent;b.textContent='✓';setTimeout(()=>b.textContent=t,1200)}})}}</script>
</body></html>"#,
        lang = if ru { "ru" } else { "en" },
        font = crate::util::b64(crate::web::assets::DOT_FONT),
        title = html_escape(title),
        name = html_escape(&u.name),
        scls = status.1,
        stxt = status.0,
        l_user = t("Пользователь", "User"),
        l_status = t("Статус", "Status"),
        l_traffic = t("Трафик", "Traffic"),
        l_expire = t("Действует до", "Expires"),
        l_copy = t("Скопировать ссылку подписки", "Copy subscription link"),
        l_hint = t(
            "Отсканируйте QR-код в приложении или нажмите кнопку своего приложения ниже — подписка добавится автоматически.",
            "Scan the QR code in your app or tap your app below to import the subscription."
        ),
        l_apps = t("Добавить в приложение", "Add to app"),
        l_links = t("Отдельные ссылки", "Individual links"),
    )
}
