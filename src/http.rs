//! Minimal HTTP(S) client on top of hyper (already in the dependency tree):
//! one connection per request, which is plenty for subscriptions, nodes and Telegram.

use crate::util::{Error, Result};
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::header::HeaderMap;
use hyper::{Method, Request, Uri};
use hyper_util::rt::TokioIo;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use sha2::{Digest, Sha256};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;

/// How the server certificate is checked.
#[derive(Clone, Debug, Default)]
pub enum Tls {
    /// Normal web PKI (Mozilla roots).
    #[default]
    WebPki,
    /// Self-signed certificate pinned by the SHA-256 of its DER (hex). Used for nodes.
    Pinned(String),
}

#[derive(Clone, Debug)]
pub struct Opts {
    pub timeout: Duration,
    pub max_body: usize,
    pub tls: Tls,
    /// Connect to this address instead of resolving the URL host (the host is still used for SNI/Host).
    pub connect_to: Option<SocketAddr>,
    pub redirects: u8,
    pub headers: Vec<(String, String)>,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            timeout: Duration::from_secs(20),
            max_body: 8 << 20,
            tls: Tls::WebPki,
            connect_to: None,
            redirects: 5,
            headers: vec![],
        }
    }
}

pub struct Resp {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl Resp {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    pub fn json(&self) -> Result<serde_json::Value> {
        Ok(serde_json::from_slice(&self.body)?)
    }
}

pub async fn get(url: &str, o: &Opts) -> Result<Resp> {
    request(Method::GET, url, None, Bytes::new(), o).await
}

pub async fn post_json(url: &str, v: &serde_json::Value, o: &Opts) -> Result<Resp> {
    request(Method::POST, url, Some("application/json"), Bytes::from(serde_json::to_vec(v)?), o).await
}

pub async fn request(method: Method, url: &str, ctype: Option<&str>, body: Bytes, o: &Opts) -> Result<Resp> {
    let mut url = url.to_string();
    for _ in 0..=o.redirects {
        let r = tokio::time::timeout(o.timeout, once(method.clone(), &url, ctype, body.clone(), o))
            .await
            .map_err(|_| Error(format!("timeout after {} s", o.timeout.as_secs())))??;
        if matches!(r.status, 301 | 302 | 303 | 307 | 308) && method == Method::GET {
            if let Some(loc) = r.headers.get("location").and_then(|v| v.to_str().ok()) {
                url = resolve(&url, loc);
                continue;
            }
        }
        return Ok(r);
    }
    Err(Error("too many redirects".into()))
}

fn resolve(base: &str, loc: &str) -> String {
    if loc.contains("://") {
        return loc.to_string();
    }
    let scheme_end = base.find("://").map(|i| i + 3).unwrap_or(0);
    let host_end = base[scheme_end..].find('/').map(|i| i + scheme_end).unwrap_or(base.len());
    if loc.starts_with('/') {
        format!("{}{}", &base[..host_end], loc)
    } else {
        let dir_end = base.rfind('/').filter(|&i| i >= host_end).unwrap_or(host_end);
        format!("{}/{}", &base[..dir_end], loc)
    }
}

async fn once(method: Method, url: &str, ctype: Option<&str>, body: Bytes, o: &Opts) -> Result<Resp> {
    let uri: Uri = url.parse().map_err(|e| Error(format!("bad URL: {e}")))?;
    let https = match uri.scheme_str() {
        Some("https") => true,
        Some("http") => false,
        _ => return Err("only http:// and https:// URLs are supported".into()),
    };
    let host = uri.host().ok_or("URL without a host")?.trim_matches(|c| c == '[' || c == ']').to_string();
    let port = uri.port_u16().unwrap_or(if https { 443 } else { 80 });
    let addrs: Vec<SocketAddr> = match o.connect_to {
        Some(a) => vec![a],
        None => tokio::net::lookup_host((host.as_str(), port)).await?.collect(),
    };
    if addrs.is_empty() {
        return Err(Error(format!("cannot resolve {host}")));
    }
    let mut last = None;
    let mut tcp = None;
    for a in &addrs {
        match tokio::time::timeout(Duration::from_secs(8), TcpStream::connect(a)).await {
            Ok(Ok(t)) => {
                tcp = Some(t);
                break;
            }
            Ok(Err(e)) => last = Some(e.to_string()),
            Err(_) => last = Some(format!("connect to {a} timed out")),
        }
    }
    let tcp = tcp.ok_or_else(|| Error(format!("cannot connect to {host}: {}", last.unwrap_or_default())))?;
    let _ = tcp.set_nodelay(true);
    let host_hdr = match (uri.port_u16(), host.contains(':')) {
        (Some(p), true) => format!("[{host}]:{p}"),
        (Some(p), false) => format!("{host}:{p}"),
        (None, true) => format!("[{host}]"),
        (None, false) => host.clone(),
    };
    let mut rb = Request::builder()
        .method(method)
        .uri(uri.path_and_query().map(|p| p.as_str()).unwrap_or("/"))
        .header("host", host_hdr)
        .header("accept", "*/*");
    if !o.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("user-agent")) {
        rb = rb.header("user-agent", concat!("pRAY/", env!("CARGO_PKG_VERSION")));
    }
    if let Some(ct) = ctype {
        rb = rb.header("content-type", ct);
    }
    for (k, v) in &o.headers {
        rb = rb.header(k.as_str(), v.as_str());
    }
    let req = rb.body(Full::new(body))?;
    if https {
        let name = ServerName::try_from(host.clone()).map_err(|_| Error(format!("bad host name: {host}")))?;
        let tls = tokio_rustls::TlsConnector::from(client_config(&o.tls)).connect(name, tcp).await?;
        send(TokioIo::new(tls), req, o.max_body).await
    } else {
        send(TokioIo::new(tcp), req, o.max_body).await
    }
}

async fn send<T>(io: T, req: Request<Full<Bytes>>, max: usize) -> Result<Resp>
where
    T: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    let (mut tx, conn) = hyper::client::conn::http1::handshake(io).await?;
    tokio::spawn(async move {
        let _ = conn.await;
    });
    let resp = tx.send_request(req).await?;
    let status = resp.status().as_u16();
    let headers = resp.headers().clone();
    let body = Limited::new(resp.into_body(), max)
        .collect()
        .await
        .map_err(|e| Error(format!("response body: {e}")))?
        .to_bytes();
    Ok(Resp { status, headers, body })
}

#[allow(deprecated)]
fn client_config(t: &Tls) -> Arc<rustls::ClientConfig> {
    let mut c = match t {
        Tls::WebPki => {
            let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
            rustls::ClientConfig::builder().with_root_certificates(roots).with_no_client_auth()
        }
        Tls::Pinned(pin) => rustls::ClientConfig::builder()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pin(pin.to_lowercase())))
            .with_no_client_auth(),
    };
    c.alpn_protocols = vec![b"http/1.1".to_vec()];
    Arc::new(c)
}

/// SHA-256 of a certificate's DER, lowercase hex.
pub fn cert_sha256(der: &[u8]) -> String {
    Sha256::digest(der).iter().map(|b| format!("{b:02x}")).collect()
}

/// Accepts exactly one certificate: the pinned one. Handshake signatures are still verified.
#[derive(Debug)]
struct Pin(String);

impl rustls::client::danger::ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        if cert_sha256(end_entity.as_ref()) == self.0 {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("node certificate does not match the pinned fingerprint".into()))
        }
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &algs())
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &algs())
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        algs().supported_schemes()
    }
}

#[allow(deprecated)]
fn algs() -> rustls::crypto::WebPkiSupportedAlgorithms {
    rustls::crypto::ring::default_provider().signature_verification_algorithms
}
