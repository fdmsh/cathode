//! Автонастройка: ключи Reality, подбор SNI, свободные порты, внешний IP, сертификат панели.

use crate::db::Inbound;
use crate::util::{b64, b64url, b64url_decode, rand_bytes, rand_hex, rand_lower, Result};
use serde::Serialize;
use serde_json::json;
use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Кандидаты для маскировки Reality: крупные сайты с TLS 1.3 + HTTP/2,
/// которые обычно не заблокированы и не вызывают подозрений.
pub const SNI_CANDIDATES: &[&str] = &[
    "www.microsoft.com",
    "www.apple.com",
    "dl.google.com",
    "www.amd.com",
    "www.nvidia.com",
    "www.samsung.com",
    "www.asus.com",
    "www.oracle.com",
    "addons.mozilla.org",
    "www.cloudflare.com",
    "github.com",
    "www.intel.com",
    "www.dell.com",
    "www.sony.com",
    "www.yahoo.com",
    "learn.microsoft.com",
];

// ---------------- Reality ----------------

/// Пара ключей X25519 в формате xray (base64url без паддинга).
pub fn reality_keys() -> (String, String) {
    let mut k: [u8; 32] = rand_bytes();
    k[0] &= 248;
    k[31] &= 127;
    k[31] |= 64;
    let secret = x25519_dalek::StaticSecret::from(k);
    let public = x25519_dalek::PublicKey::from(&secret);
    (b64url(&k), b64url(public.as_bytes()))
}

pub fn reality_public(private: &str) -> Option<String> {
    let b = b64url_decode(private)?;
    let arr: [u8; 32] = b.try_into().ok()?;
    let secret = x25519_dalek::StaticSecret::from(arr);
    Some(b64url(x25519_dalek::PublicKey::from(&secret).as_bytes()))
}

// ---------------- порты ----------------

pub fn port_free(p: u16, busy: &HashSet<u16>, taken: &HashSet<u16>) -> bool {
    p != 0 && !busy.contains(&p) && !taken.contains(&p)
}

/// Первый свободный из предпочтительных или случайный из 20000..60000.
pub fn pick_port(preferred: &[u16], taken: &HashSet<u16>) -> u16 {
    let busy = crate::sys::busy_ports();
    for &p in preferred {
        if port_free(p, &busy, taken) {
            return p;
        }
    }
    use rand::Rng;
    let mut r = rand::thread_rng();
    loop {
        let p = r.gen_range(20000..60000);
        if port_free(p, &busy, taken) {
            return p;
        }
    }
}

// ---------------- пресеты подключений ----------------

pub struct PresetCtx {
    pub sni: String,
    pub taken_ports: HashSet<u16>,
}

fn reality_stream(network: &str, sni: &str, extra_net: serde_json::Value) -> (serde_json::Value, String) {
    let (private, public) = reality_keys();
    let mut s = json!({
        "network": network,
        "security": "reality",
        "realitySettings": {
            "show": false,
            "target": format!("{sni}:443"),
            "xver": 0,
            "serverNames": [sni],
            "privateKey": private,
            "shortIds": [rand_hex(8)]
        }
    });
    if let Some(o) = extra_net.as_object() {
        for (k, v) in o {
            s[k] = v.clone();
        }
    }
    (s, public)
}

/// Готовые конфигурации «в один клик». kind: reality | xhttp | ss2022 | trojan-reality
pub fn preset(kind: &str, ctx: &PresetCtx) -> Option<Inbound> {
    let sni = if ctx.sni.is_empty() { "www.microsoft.com" } else { ctx.sni.as_str() };
    let mut ib = Inbound { enabled: true, ..Default::default() };
    match kind {
        "reality" => {
            ib.protocol = "vless".into();
            ib.port = pick_port(&[443, 8443, 2053, 2083, 2087, 2096], &ctx.taken_ports);
            ib.remark = "VLESS Reality".into();
            let (stream, public) = reality_stream("raw", sni, json!({}));
            ib.stream = stream;
            ib.settings = json!({"decryption": "none"});
            ib.extra = json!({"publicKey": public, "fp": "chrome", "flow": "xtls-rprx-vision"});
        }
        "xhttp" => {
            ib.protocol = "vless".into();
            ib.port = pick_port(&[8443, 2053, 2083, 2087, 2096, 443], &ctx.taken_ports);
            ib.remark = "VLESS XHTTP".into();
            let path = format!("/{}", rand_lower(10));
            let (stream, public) =
                reality_stream("xhttp", sni, json!({"xhttpSettings": {"path": path, "mode": "auto"}}));
            ib.stream = stream;
            ib.settings = json!({"decryption": "none"});
            ib.extra = json!({"publicKey": public, "fp": "chrome", "flow": ""});
        }
        "trojan-reality" => {
            ib.protocol = "trojan".into();
            ib.port = pick_port(&[2083, 2087, 2096, 8443], &ctx.taken_ports);
            ib.remark = "Trojan Reality".into();
            let (stream, public) = reality_stream("raw", sni, json!({}));
            ib.stream = stream;
            ib.settings = json!({});
            ib.extra = json!({"publicKey": public, "fp": "chrome"});
        }
        "ss2022" => {
            ib.protocol = "shadowsocks".into();
            ib.port = pick_port(&[], &ctx.taken_ports);
            ib.remark = "Shadowsocks 2022".into();
            let key: [u8; 16] = rand_bytes();
            ib.settings = json!({"method": "2022-blake3-aes-128-gcm", "password": b64(&key), "network": "tcp,udp"});
            ib.stream = json!({});
            ib.extra = json!({});
        }
        _ => return None,
    }
    ib.tag = format!("{}-{}", kind, ib.port);
    Some(ib)
}

// ---------------- подбор SNI ----------------

#[derive(Serialize, Clone)]
pub struct SniResult {
    pub domain: String,
    pub ok: bool,
    pub ms: u64,
    pub tls13: bool,
    pub h2: bool,
    pub x25519: bool,
    pub error: String,
}

#[allow(deprecated)]
fn tls_client() -> Arc<rustls::ClientConfig> {
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let mut c = rustls::ClientConfig::builder().with_root_certificates(roots).with_no_client_auth();
    c.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Arc::new(c)
}

async fn check_sni(domain: String, cfg: Arc<rustls::ClientConfig>) -> SniResult {
    let mut r = SniResult {
        domain: domain.clone(),
        ok: false,
        ms: 0,
        tls13: false,
        h2: false,
        x25519: false,
        error: String::new(),
    };
    let t = Instant::now();
    let fut = async {
        let tcp = TcpStream::connect((domain.as_str(), 443)).await?;
        let name = rustls::pki_types::ServerName::try_from(domain.clone())
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let conn = tokio_rustls::TlsConnector::from(cfg).connect(name, tcp).await?;
        Ok::<_, std::io::Error>(conn)
    };
    match tokio::time::timeout(Duration::from_secs(4), fut).await {
        Ok(Ok(conn)) => {
            r.ms = t.elapsed().as_millis() as u64;
            let (_, c) = conn.get_ref();
            r.tls13 = c.protocol_version() == Some(rustls::ProtocolVersion::TLSv1_3);
            r.h2 = c.alpn_protocol() == Some(b"h2");
            r.x25519 = c
                .negotiated_key_exchange_group()
                .map(|g| matches!(g.name(), rustls::NamedGroup::X25519) || format!("{:?}", g.name()).contains("X25519"))
                .unwrap_or(false);
            r.ok = r.tls13 && r.h2 && r.x25519;
            if !r.ok {
                r.error = "нет TLS 1.3 / HTTP2 / X25519".into();
            }
        }
        Ok(Err(e)) => r.error = e.to_string(),
        Err(_) => r.error = "таймаут".into(),
    }
    r
}

/// Параллельная проверка доменов с сервера; лучшие (быстрые и подходящие) — первыми.
pub async fn sni_scan(domains: &[String]) -> Vec<SniResult> {
    let cfg = tls_client();
    let tasks: Vec<_> = domains.iter().map(|d| tokio::spawn(check_sni(d.clone(), cfg.clone()))).collect();
    let mut out = vec![];
    for t in tasks {
        if let Ok(r) = t.await {
            out.push(r);
        }
    }
    out.sort_by_key(|r| (!r.ok, r.ms));
    out
}

pub async fn best_sni() -> String {
    let d: Vec<String> = SNI_CANDIDATES.iter().map(|s| s.to_string()).collect();
    sni_scan(&d)
        .await
        .into_iter()
        .find(|r| r.ok)
        .map(|r| r.domain)
        .unwrap_or_else(|| "www.microsoft.com".into())
}

// ---------------- внешний IP ----------------

async fn http_get_plain(host: &str, path: &str) -> Option<String> {
    let fut = async {
        let mut s = TcpStream::connect((host, 80)).await.ok()?;
        let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: curl/8\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).await.ok()?;
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await.ok()?;
        let text = String::from_utf8_lossy(&buf).to_string();
        let body = text.split("\r\n\r\n").nth(1)?.trim().to_string();
        Some(body)
    };
    tokio::time::timeout(Duration::from_secs(5), fut).await.ok().flatten()
}

pub async fn public_ip() -> Option<String> {
    for (h, p) in [("api.ipify.org", "/"), ("ifconfig.me", "/ip"), ("icanhazip.com", "/"), ("ipv4.icanhazip.com", "/")] {
        if let Some(body) = http_get_plain(h, p).await {
            // ответ может быть в chunked-кодировке — берём последнюю строку, похожую на IP
            for line in body.lines().rev() {
                if let Ok(ip) = line.trim().parse::<IpAddr>() {
                    return Some(ip.to_string());
                }
            }
        }
    }
    // запасной вариант: адрес исходящего интерфейса
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("1.1.1.1:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

// ---------------- сертификат панели ----------------

pub fn self_signed(host: &str) -> Result<(String, String)> {
    let mut names = vec!["localhost".to_string()];
    if !host.is_empty() && host != "localhost" {
        names.insert(0, host.to_string());
    }
    let ck = rcgen::generate_simple_self_signed(names).map_err(|e| e.to_string())?;
    Ok((ck.cert.pem(), ck.key_pair.serialize_pem()))
}
