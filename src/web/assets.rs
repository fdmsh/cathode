//! Web UI embedded in the binary: compressed once at startup, served with an ETag.

use crate::app::App;
use axum::extract::{Path, State};
use axum::body::Body;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use flate2::write::GzEncoder;
use flate2::Compression;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, OnceLock};

const INDEX: &str = include_str!("../../web/index.html");
const FILES: &[(&str, &str, &[u8])] = &[
    ("app.js", "text/javascript; charset=utf-8", include_bytes!("../../web/app.js")),
    ("app.css", "text/css; charset=utf-8", include_bytes!("../../web/app.css")),
    // display face for titles and numbers: Inter, optical size 32, weights 300-700, Latin + Cyrillic
    // (SIL OFL 1.1, see web/fonts/OFL.txt)
    ("display.woff2", "font/woff2", include_bytes!("../../web/fonts/display.woff2")),
];

/// One weight (600) of the display face, inlined into pages outside the panel
/// (the subscription page can't link to panel assets).
pub const DISPLAY_FONT_600: &[u8] = include_bytes!("../../web/fonts/display-600.woff2");

struct Asset {
    mime: &'static str,
    raw: Vec<u8>,
    gz: Vec<u8>,
    etag: String,
}

fn gzip(b: &[u8]) -> Vec<u8> {
    let mut e = GzEncoder::new(Vec::new(), Compression::best());
    e.write_all(b).unwrap();
    e.finish().unwrap()
}

fn hash(b: &[u8]) -> String {
    Sha256::digest(b).iter().take(6).map(|x| format!("{x:02x}")).collect()
}

fn assets() -> &'static HashMap<&'static str, Asset> {
    static A: OnceLock<HashMap<&'static str, Asset>> = OnceLock::new();
    A.get_or_init(|| {
        FILES
            .iter()
            .map(|(name, mime, body)| {
                let raw = body.to_vec();
                (*name, Asset { mime, gz: gzip(&raw), etag: format!("\"{}\"", hash(&raw)), raw })
            })
            .collect()
    })
}

fn version() -> &'static str {
    static V: OnceLock<String> = OnceLock::new();
    V.get_or_init(|| {
        let mut all = Vec::new();
        for (_, _, b) in FILES {
            all.extend_from_slice(b);
        }
        hash(&all)
    })
}

fn accepts_gzip(h: &HeaderMap) -> bool {
    h.get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.contains("gzip"))
        .unwrap_or(false)
}

pub async fn index(State(app): State<Arc<App>>, h: HeaderMap) -> Response {
    let s = app.settings();
    let body = INDEX.replace("{{BASE}}", &s.panel_path).replace("{{V}}", version());
    let gz = accepts_gzip(&h);
    let mut r = if gz { gzip(body.as_bytes()).into_response() } else { body.into_response() };
    let hm = r.headers_mut();
    hm.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    hm.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    hm.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    hm.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    hm.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    if gz {
        hm.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    }
    r
}

pub async fn file(Path(name): Path<String>, h: HeaderMap) -> Response {
    let Some(a) = assets().get(name.as_str()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if h.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(a.etag.as_str()) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let common = [
        (header::CONTENT_TYPE, a.mime.to_string()),
        (header::ETAG, a.etag.clone()),
        (header::CACHE_CONTROL, "public, max-age=31536000, immutable".to_string()),
        (header::VARY, "Accept-Encoding".to_string()),
    ];
    // the data lives for the whole process lifetime — serve it without copying
    if accepts_gzip(&h) {
        let mut r = (common, Body::from(a.gz.as_slice())).into_response();
        r.headers_mut().insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        r
    } else {
        (common, Body::from(a.raw.as_slice())).into_response()
    }
}
