//! Third-party subscriptions: periodic fetch, use as the server's exit, pass-through to users.

use crate::app::App;
use crate::util::{now, Error, Result};
use crate::{http, linkparse, log, routing};
use std::sync::Arc;
use std::time::Duration;

/// Downloads a subscription and returns its links.
pub async fn fetch(url: &str) -> Result<Vec<String>> {
    let o = http::Opts {
        timeout: Duration::from_secs(25),
        max_body: 4 << 20,
        // most panels serve the plain base64 list to v2rayN-like clients
        headers: vec![("user-agent".into(), "v2rayN/7.10".into())],
        ..Default::default()
    };
    let r = http::get(url, &o).await?;
    if !r.ok() {
        return Err(Error(format!("HTTP {}", r.status)));
    }
    let links = linkparse::sub_links(&r.body);
    if links.is_empty() {
        return Err("no links found in the response".into());
    }
    Ok(links)
}

/// The set of exit candidates (order-insensitive: providers that shuffle their list
/// must not cause an xray restart on every refresh).
fn exits_fingerprint(app: &App) -> String {
    let mut v: Vec<String> = routing::exits(&app.db, &app.settings(), &Default::default()).into_iter().map(|e| e.key).collect();
    v.sort();
    v.join("\n")
}

/// Refreshes one source. Restarts xray only when the set of exit servers actually changed;
/// if xray rejects the new servers, the previous list is restored.
pub async fn refresh(app: &App, id: i64) -> Result<usize> {
    let e = app.db.ext_sub(id)?.ok_or("subscription not found")?;
    let links = match fetch(&e.url).await {
        Ok(l) => l,
        Err(err) => {
            app.db.set_ext_sub_fetch(id, None, &err.0)?;
            return Err(err);
        }
    };
    let before = exits_fingerprint(app);
    app.db.set_ext_sub_fetch(id, Some(&links.join("\n")), "")?;
    if exits_fingerprint(app) != before {
        if let Err(err) = app.apply_all().await {
            app.db.set_ext_sub_fetch(id, Some(&e.links), &format!("xray rejected the new servers: {err}"))?;
            let _ = app.apply_all().await;
            return Err(err);
        }
        log!("exit servers updated from \"{}\"", e.name);
    }
    Ok(links.len())
}

pub async fn refresh_loop(app: Arc<App>) {
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        let t = now();
        for e in app.db.ext_subs().unwrap_or_default() {
            if e.enabled && t - e.fetched_at >= e.update_hours.clamp(1, 168) * 3600 {
                if let Err(err) = refresh(&app, e.id).await {
                    log!("subscription \"{}\": {err}", e.name);
                }
            }
        }
    }
}
