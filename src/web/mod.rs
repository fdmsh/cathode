//! Panel HTTP(S) server: routing, auth, static assets.

pub mod api;
mod rapi;
mod napi;
pub mod assets;
pub mod sub;

use crate::app::App;
use crate::log;
use crate::util::Error;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

pub const COOKIE: &str = "cathode_sid";

pub struct ApiErr(pub StatusCode, pub String);

impl IntoResponse for ApiErr {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}

impl From<Error> for ApiErr {
    fn from(e: Error) -> Self {
        ApiErr(StatusCode::BAD_REQUEST, e.0)
    }
}

pub type ApiResult<T> = Result<T, ApiErr>;

pub fn bad(msg: impl Into<String>) -> ApiErr {
    ApiErr(StatusCode::BAD_REQUEST, msg.into())
}

pub fn token_hash(t: &str) -> String {
    let h = Sha256::digest(t.as_bytes());
    h.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn cookie_value(h: &HeaderMap, name: &str) -> Option<String> {
    for v in h.get_all(header::COOKIE) {
        let Ok(s) = v.to_str() else { continue };
        for part in s.split(';') {
            if let Some((k, val)) = part.trim().split_once('=') {
                if k == name {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

/// Session check + CSRF protection (Origin must match Host).
async fn auth(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    if req.method() != Method::GET && req.method() != Method::HEAD {
        let h = req.headers();
        if let Some(origin) = h.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
            let host = h.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
            let o = origin.split("://").nth(1).unwrap_or(origin);
            if o != host {
                return ApiErr(StatusCode::FORBIDDEN, "bad origin".into()).into_response();
            }
        }
    }
    let ok = cookie_value(req.headers(), COOKIE)
        .map(|t| app.db.session_valid(&token_hash(&t)))
        .unwrap_or(false);
    if !ok {
        return ApiErr(StatusCode::UNAUTHORIZED, "unauthorized".into()).into_response();
    }
    next.run(req).await
}

async fn not_found() -> Response {
    (StatusCode::NOT_FOUND, [(header::CONTENT_TYPE, "text/plain")], "404 page not found").into_response()
}

pub fn router(app: Arc<App>) -> Router {
    let s = app.settings();
    let base = s.panel_path.clone();
    let p = |x: &str| format!("{base}{x}");

    let protected = Router::new()
        .route(&p("api/me"), get(api::me))
        .route(&p("api/logout"), post(api::logout))
        .route(&p("api/status"), get(api::status))
        .route(&p("api/inbounds"), get(api::inbounds_list).post(api::inbound_create))
        .route(&p("api/inbounds/{id}"), put(api::inbound_update).delete(api::inbound_delete))
        .route(&p("api/presets/{kind}"), get(api::preset))
        .route(&p("api/sni-scan"), get(api::sni_scan))
        .route(&p("api/reality-keys"), get(api::reality_keys))
        .route(&p("api/users"), get(api::users_list).post(api::user_create))
        .route(&p("api/users/bulk"), post(api::users_bulk))
        .route(&p("api/users/{id}"), get(api::user_get).put(api::user_update).delete(api::user_delete))
        .route(&p("api/users/{id}/reset"), post(api::user_reset))
        .route(&p("api/users/{id}/revoke"), post(api::user_revoke))
        .route(&p("api/qr"), get(api::qr))
        .route(&p("api/settings"), get(api::settings_get).put(api::settings_put))
        .route(&p("api/detect-ip"), get(api::detect_ip))
        .route(&p("api/telegram/test"), post(api::telegram_test))
        .route(&p("api/password"), post(api::password))
        .route(&p("api/xray/restart"), post(api::xray_restart))
        .route(&p("api/xray/logs"), get(api::xray_logs))
        .route(&p("api/xray/config"), get(api::xray_config))
        .route(&p("api/backup"), get(api::backup))
        .route(&p("api/nodes"), get(napi::list).post(napi::create))
        .route(&p("api/nodes/{id}"), put(napi::update).delete(napi::delete))
        .route(&p("api/nodes/{id}/sync"), post(napi::sync))
        .route(&p("api/routing"), get(rapi::routing))
        .route(&p("api/extsubs"), post(rapi::ext_create))
        .route(&p("api/extsubs/{id}"), put(rapi::ext_update).delete(rapi::ext_delete))
        .route(&p("api/extsubs/{id}/refresh"), post(rapi::ext_refresh))
        .route(&p("api/bundles/{kind}"), post(rapi::bundle))
        .route_layer(middleware::from_fn_with_state(app.clone(), auth));

    let mut public = Router::new()
        .route(&base, get(assets::index))
        .route(&p("assets/{file}"), get(assets::file))
        .route(&p("api/login"), post(api::login))
        .route(&format!("{}{{token}}", s.sub_path), get(sub::handler));
    if base != "/" {
        let b = base.clone();
        public = public.route(base.trim_end_matches('/'), get(move || async move { Redirect::permanent(&b) }));
    }
    public.merge(protected).fallback(not_found).with_state(app)
}

/// Load the panel TLS certificate (a self-signed one is created automatically).
async fn tls_config(app: &App) -> crate::util::Result<axum_server::tls_rustls::RustlsConfig> {
    let s = app.settings();
    let (cert, key) = if s.panel_tls == "custom" && !s.tls_cert.is_empty() {
        (std::path::PathBuf::from(&s.tls_cert), std::path::PathBuf::from(&s.tls_key))
    } else {
        let c = app.data_dir.join("panel.crt");
        let k = app.data_dir.join("panel.key");
        if !c.is_file() || !k.is_file() {
            let (cp, kp) = crate::setup::self_signed(&s.server_host)?;
            std::fs::write(&c, cp)?;
            std::fs::write(&k, kp)?;
            crate::xray::set_private(&k);
            log!("created a self-signed panel certificate");
        }
        (c, k)
    };
    axum_server::tls_rustls::RustlsConfig::from_pem_file(cert, key)
        .await
        .map_err(|e| Error(format!("panel certificate: {e}")))
}

/// Enables TCP_NODELAY: without it, multi-segment responses stall for ~40 ms
/// (Nagle's algorithm + delayed ACK on the client).
#[derive(Clone, Copy)]
pub(crate) struct NoDelay;

impl<S> axum_server::accept::Accept<tokio::net::TcpStream, S> for NoDelay {
    type Stream = tokio::net::TcpStream;
    type Service = S;
    type Future = std::future::Ready<std::io::Result<(tokio::net::TcpStream, S)>>;
    fn accept(&self, stream: tokio::net::TcpStream, service: S) -> Self::Future {
        let _ = stream.set_nodelay(true);
        std::future::ready(Ok((stream, service)))
    }
}

/// Web server loop: restarts on port/path/TLS changes without stopping xray.
pub async fn serve(app: Arc<App>) {
    loop {
        let s = app.settings();
        let ip: IpAddr = s.panel_listen.parse().unwrap_or(IpAddr::from([0, 0, 0, 0]));
        let addr = SocketAddr::new(ip, s.panel_port);
        let svc = router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
        let handle = axum_server::Handle::new();
        let task = if s.tls_on() {
            match tls_config(&app).await {
                Ok(cfg) => {
                    let acc = axum_server::tls_rustls::RustlsAcceptor::new(cfg).acceptor(NoDelay);
                    let srv = axum_server::bind(addr).acceptor(acc).handle(handle.clone());
                    tokio::spawn(async move { srv.serve(svc).await })
                }
                Err(e) => {
                    log!("{e}; panel started without TLS");
                    let srv = axum_server::bind(addr).acceptor(NoDelay).handle(handle.clone());
                    tokio::spawn(async move { srv.serve(svc).await })
                }
            }
        } else {
            let srv = axum_server::bind(addr).acceptor(NoDelay).handle(handle.clone());
            tokio::spawn(async move { srv.serve(svc).await })
        };
        log!("panel: {} (listening on {addr})", s.panel_url());
        tokio::select! {
            r = task => {
                log!("web server stopped: {:?}; retrying in 5 s", r);
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            _ = app.web_restart.notified() => {
                handle.graceful_shutdown(Some(Duration::from_secs(2)));
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        }
    }
}
