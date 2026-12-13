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
    let mut list = links::user_links(&inbounds, &u, &s.server_host);
    // servers from third-party subscriptions: the panel can't meter or cut them off,
    // so they are only given to users who are currently active
    if u.status(now()) == "active" {
        for e in app.db.ext_subs().unwrap_or_default() {
            if e.enabled && e.in_user_subs {
                for l in e.link_list() {
                    // broken links of a known type are dropped; unknown types are passed through as is
                    let name = match crate::linkparse::parse(l) {
                        Ok(x) => x.name,
                        Err(_) if crate::linkparse::is_known(l) => continue,
                        Err(_) => String::new(),
                    };
                    list.push((if name.is_empty() { e.name.clone() } else { name }, l.to_string()));
                }
            }
        }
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
<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect width='32' height='32' rx='8' fill='%234f8cff'/%3E%3Cpath d='M6.5 10.5C7.1 8.9 8.1 8 10 8h15.5M11.5 8v17M20 8v5.5a5 5 0 0 1-5 5h-3.5' stroke='white' stroke-width='3' fill='none' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E">
<style>
:root{{color-scheme:light dark;--bg:#0f1115;--card:#181b22;--tx:#e8eaf0;--mut:#8b93a7;--ac:#4f8cff;--ok:#2fbf71;--bad:#ef5350;--ln:#262a35}}
@media(prefers-color-scheme:light){{:root{{--bg:#f4f6fa;--card:#fff;--tx:#151821;--mut:#667085;--ln:#e4e7ee}}}}
*{{box-sizing:border-box}}body{{margin:0;font:15px/1.5 system-ui,-apple-system,Segoe UI,Roboto,sans-serif;background:var(--bg);color:var(--tx)}}
.w{{max-width:520px;margin:0 auto;padding:20px 16px 40px}}h1{{font-size:22px;margin:4px 0 16px}}
.c{{background:var(--card);border:1px solid var(--ln);border-radius:14px;padding:16px;margin-bottom:14px}}
.row{{display:flex;justify-content:space-between;padding:6px 0;gap:12px}}.row span:first-child{{color:var(--mut)}}
.ok{{color:var(--ok);font-weight:600}}.bad{{color:var(--bad);font-weight:600}}
.bar{{height:6px;background:var(--ln);border-radius:4px;overflow:hidden;margin-top:6px}}.bar i{{display:block;height:100%;background:var(--ac)}}
.qr{{display:flex;justify-content:center}}.qr svg{{width:220px;height:220px;border-radius:10px}}
.btn,button{{display:inline-block;background:var(--ac);color:#fff;border:0;border-radius:10px;padding:10px 14px;font:inherit;text-decoration:none;cursor:pointer;margin:4px 4px 0 0}}
.full{{width:100%;margin:10px 0 0}}.apps{{display:flex;flex-wrap:wrap}}
.ln{{display:flex;align-items:center;justify-content:space-between;gap:8px;padding:6px 0;border-top:1px solid var(--ln)}}.ln:first-of-type{{border-top:0}}
.ln button{{padding:6px 10px;font-size:13px;margin:0}}.mut{{color:var(--mut);font-size:13px}}
</style></head><body><div class="w">
<h1>{title}</h1>
<div class="c">
<div class="row"><span>{l_user}</span><b>{name}</b></div>
<div class="row"><span>{l_status}</span><span class="{scls}">{stxt}</span></div>
<div class="row"><span>{l_traffic}</span><span>{traffic}</span></div>
<div class="bar"><i style="width:{pctv:.1}%"></i></div>
<div class="row"><span>{l_expire}</span><span>{expire}</span></div>
</div>
<div class="c"><div class="qr">{qr}</div>
<button class="full" onclick="cp(this)" data-v="{esc_sub}">{l_copy}</button>
<p class="mut">{l_hint}</p></div>
<div class="c"><b>{l_apps}</b><div class="apps">{app_btns}</div></div>
<div class="c"><b>{l_links}</b>{link_rows}</div>
</div>
<script>function cp(b){{navigator.clipboard.writeText(b.dataset.v).then(()=>{{const t=b.textContent;b.textContent='✓';setTimeout(()=>b.textContent=t,1200)}})}}</script>
</body></html>"#,
        lang = if ru { "ru" } else { "en" },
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
