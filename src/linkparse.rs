//! Parsing client links (vless:// vmess:// trojan:// ss://) and subscription bodies
//! into xray outbounds — the inverse of `links.rs`.

use crate::util::{Error, Result};
use base64::Engine;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// One server from a link or a subscription.
#[derive(Debug, Clone)]
pub struct Server {
    pub name: String,
    pub proto: String,
    pub host: String,
    pub port: u16,
    /// xray outbound without a tag. `None` when xray can't dial this link (e.g. hysteria2).
    pub outbound: Option<Value>,
}

/// Lenient base64: standard or URL-safe alphabet, with or without padding, whitespace ignored.
pub fn b64_any(s: &str) -> Option<Vec<u8>> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let clean = clean.trim_end_matches('=');
    use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
    STANDARD_NO_PAD.decode(clean).or_else(|_| URL_SAFE_NO_PAD.decode(clean)).ok()
}

/// Extracts link lines from a subscription body: plain text or base64 of a link list.
pub fn sub_links(body: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(body);
    let plain: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| is_link(l))
        .map(String::from)
        .collect();
    if !plain.is_empty() {
        return plain;
    }
    match b64_any(text.trim()) {
        Some(dec) => String::from_utf8_lossy(&dec)
            .lines()
            .map(str::trim)
            .filter(|l| is_link(l))
            .map(String::from)
            .collect(),
        None => vec![],
    }
}

/// A link type this parser understands (so a parse error means the link is broken).
pub fn is_known(l: &str) -> bool {
    let scheme = l.split_once("://").map(|(s, _)| s.to_ascii_lowercase()).unwrap_or_default();
    matches!(scheme.as_str(), "vless" | "vmess" | "trojan" | "ss")
}

fn is_link(l: &str) -> bool {
    match l.split_once("://") {
        Some((scheme, rest)) => {
            !rest.is_empty()
                && !scheme.is_empty()
                && scheme.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && !matches!(scheme, "http" | "https")
        }
        None => false,
    }
}

pub fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        // '+' is kept as is: it is common in raw base64 passwords
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn split_host_port(hp: &str) -> Result<(String, u16)> {
    let (h, p) = if let Some(rest) = hp.strip_prefix('[') {
        let (h, tail) = rest.split_once(']').ok_or("bad IPv6 address")?;
        (h.to_string(), tail.trim_start_matches(':'))
    } else {
        let (h, p) = hp.rsplit_once(':').ok_or("port is missing")?;
        (h.to_string(), p)
    };
    let port: u16 = p.trim_end_matches('/').parse().map_err(|_| Error(format!("bad port: {p}")))?;
    if h.is_empty() || port == 0 {
        return Err("bad host or port".into());
    }
    Ok((h, port))
}

/// `scheme://userinfo@host:port?query#name` split into parts.
struct Url {
    user: String,
    host: String,
    port: u16,
    q: HashMap<String, String>,
    name: String,
}

fn parse_url(rest: &str) -> Result<Url> {
    let (rest, name) = match rest.split_once('#') {
        Some((a, b)) => (a, pct_decode(b)),
        None => (rest, String::new()),
    };
    let (rest, query) = match rest.split_once('?') {
        Some((a, b)) => (a, b),
        None => (rest, ""),
    };
    let (user, hp) = rest.rsplit_once('@').ok_or("missing user@host")?;
    let (host, port) = split_host_port(hp.trim_end_matches('/'))?;
    let q = query
        .split('&')
        .filter_map(|kv| kv.split_once('=').or(Some((kv, ""))))
        .filter(|(k, _)| !k.is_empty())
        .map(|(k, v)| (k.to_string(), pct_decode(v)))
        .collect();
    Ok(Url { user: pct_decode(user), host, port, q, name })
}

fn g<'a>(q: &'a HashMap<String, String>, k: &str) -> &'a str {
    q.get(k).map(String::as_str).unwrap_or("")
}

/// streamSettings from link query parameters (shared by vless/trojan and vmess).
fn stream(q: &HashMap<String, String>, default_sec: &str) -> Result<Value> {
    let net = match g(q, "type") {
        "" | "tcp" | "raw" => "raw",
        "splithttp" => "xhttp",
        "h2" | "http" => return Err("HTTP/2 transport is no longer supported by xray".into()),
        "quic" => return Err("QUIC transport is no longer supported by xray".into()),
        n @ ("ws" | "grpc" | "xhttp" | "httpupgrade" | "kcp" | "mkcp") => n,
        other => return Err(Error(format!("unsupported transport: {other}"))),
    };
    let net = if net == "mkcp" { "kcp" } else { net };
    let sec = match g(q, "security") {
        "" => default_sec,
        s => s,
    };
    let mut ss = Map::new();
    ss.insert("network".into(), net.into());
    ss.insert("security".into(), sec.into());
    let path = g(q, "path");
    let host = g(q, "host");
    match net {
        "raw" => {
            if g(q, "headerType") == "http" {
                let mut req = json!({"path": [if path.is_empty() { "/" } else { path }]});
                if !host.is_empty() {
                    req["headers"] = json!({"Host": host.split(',').collect::<Vec<_>>()});
                }
                ss.insert("rawSettings".into(), json!({"header": {"type": "http", "request": req}}));
            }
        }
        "ws" => {
            ss.insert("wsSettings".into(), json!({"path": if path.is_empty() { "/" } else { path }, "host": host}));
        }
        "httpupgrade" => {
            ss.insert("httpupgradeSettings".into(), json!({"path": if path.is_empty() { "/" } else { path }, "host": host}));
        }
        "xhttp" => {
            let mut x = json!({
                "path": if path.is_empty() { "/" } else { path },
                "mode": if g(q, "mode").is_empty() { "auto" } else { g(q, "mode") }
            });
            if !host.is_empty() {
                x["host"] = host.into();
            }
            if let Ok(Value::Object(extra)) = serde_json::from_str::<Value>(g(q, "extra")) {
                for (k, v) in extra {
                    x[k] = v;
                }
            }
            ss.insert("xhttpSettings".into(), x);
        }
        "grpc" => {
            let sn = if g(q, "serviceName").is_empty() { path } else { g(q, "serviceName") };
            let mut x = json!({"serviceName": sn, "multiMode": g(q, "mode") == "multi"});
            if !g(q, "authority").is_empty() {
                x["authority"] = g(q, "authority").into();
            }
            ss.insert("grpcSettings".into(), x);
        }
        "kcp" => {
            let mut x = json!({"header": {"type": if g(q, "headerType").is_empty() { "none" } else { g(q, "headerType") }}});
            if !g(q, "seed").is_empty() {
                x["seed"] = g(q, "seed").into();
            }
            ss.insert("kcpSettings".into(), x);
        }
        _ => {}
    }
    let fp = if g(q, "fp").is_empty() { "chrome" } else { g(q, "fp") };
    let alpn: Vec<&str> = g(q, "alpn").split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    match sec {
        "none" | "" => {}
        "tls" => {
            let sni = if !g(q, "sni").is_empty() { g(q, "sni") } else { host };
            let mut t = json!({"fingerprint": fp});
            if !sni.is_empty() {
                t["serverName"] = sni.into();
            }
            if !alpn.is_empty() {
                t["alpn"] = json!(alpn);
            }
            if matches!(g(q, "allowInsecure"), "1" | "true") || matches!(g(q, "insecure"), "1" | "true") {
                t["allowInsecure"] = true.into();
            }
            ss.insert("tlsSettings".into(), t);
        }
        "reality" => {
            if b64_any(g(q, "pbk")).map(|k| k.len()) != Some(32) {
                return Err("Reality link with a missing or invalid public key (pbk)".into());
            }
            let sid = g(q, "sid");
            if sid.len() > 16 || sid.len() % 2 == 1 || !sid.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err("Reality link with an invalid shortId (sid)".into());
            }
            let mut r = json!({
                "serverName": g(q, "sni"),
                "fingerprint": fp,
                "publicKey": g(q, "pbk"),
                "shortId": g(q, "sid"),
            });
            if !g(q, "spx").is_empty() {
                r["spiderX"] = g(q, "spx").into();
            }
            if !g(q, "pqv").is_empty() {
                r["mldsa65Verify"] = g(q, "pqv").into();
            }
            ss.insert("realitySettings".into(), r);
        }
        other => return Err(Error(format!("unsupported security: {other}"))),
    }
    Ok(Value::Object(ss))
}

/// Parses one link. Links xray can't dial come back with `outbound: None` (and are still
/// fine to pass through to user subscriptions).
pub fn parse(link: &str) -> Result<Server> {
    let link = link.trim();
    let (scheme, rest) = link.split_once("://").ok_or("not a link")?;
    let scheme = scheme.to_ascii_lowercase();
    match scheme.as_str() {
        "vless" => {
            let u = parse_url(rest)?;
            let enc = if g(&u.q, "encryption").is_empty() { "none" } else { g(&u.q, "encryption") };
            let mut user = json!({"id": u.user, "encryption": enc});
            if !g(&u.q, "flow").is_empty() {
                user["flow"] = g(&u.q, "flow").into();
            }
            let ob = json!({
                "protocol": "vless",
                "settings": {"vnext": [{"address": u.host, "port": u.port, "users": [user]}]},
                "streamSettings": stream(&u.q, "none")?
            });
            Ok(Server { name: u.name, proto: scheme, host: u.host, port: u.port, outbound: Some(ob) })
        }
        "trojan" => {
            let u = parse_url(rest)?;
            let ob = json!({
                "protocol": "trojan",
                "settings": {"servers": [{"address": u.host, "port": u.port, "password": u.user}]},
                "streamSettings": stream(&u.q, "tls")?
            });
            Ok(Server { name: u.name, proto: scheme, host: u.host, port: u.port, outbound: Some(ob) })
        }
        "vmess" => {
            let (body, _) = rest.split_once('#').unwrap_or((rest, ""));
            let raw = b64_any(body).ok_or("vmess: bad base64")?;
            let v: Value = serde_json::from_slice(&raw).map_err(|_| Error("vmess: bad JSON".into()))?;
            let sv = |k: &str| -> String {
                match &v[k] {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => String::new(),
                }
            };
            let host = sv("add");
            let port: u16 = sv("port").parse().map_err(|_| Error("vmess: bad port".into()))?;
            let mut q: HashMap<String, String> = HashMap::new();
            q.insert("type".into(), sv("net"));
            q.insert("security".into(), if sv("tls").is_empty() { "none".into() } else { sv("tls") });
            for (k, from) in [("host", "host"), ("path", "path"), ("sni", "sni"), ("alpn", "alpn"), ("fp", "fp"), ("headerType", "type")] {
                q.insert(k.into(), sv(from));
            }
            if sv("net") == "grpc" {
                q.insert("serviceName".into(), sv("path"));
                q.insert("mode".into(), if sv("type") == "multi" { "multi".into() } else { "gun".into() });
            }
            let scy = if sv("scy").is_empty() { "auto".to_string() } else { sv("scy") };
            let ob = json!({
                "protocol": "vmess",
                "settings": {"vnext": [{"address": host, "port": port, "users": [{"id": sv("id"), "security": scy}]}]},
                "streamSettings": stream(&q, "none")?
            });
            Ok(Server { name: sv("ps"), proto: scheme, host, port, outbound: Some(ob) })
        }
        "ss" => {
            let (rest, name) = match rest.split_once('#') {
                Some((a, b)) => (a, pct_decode(b)),
                None => (rest, String::new()),
            };
            let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
            if query.contains("plugin=") {
                return Err("Shadowsocks plugins are not supported".into());
            }
            let rest = rest.trim_end_matches('/');
            // SIP002: base64(method:password)@host:port, or the legacy base64(method:password@host:port)
            let (userinfo, hp) = match rest.rsplit_once('@') {
                Some((ui, hp)) => {
                    let ui = pct_decode(ui);
                    let dec = if ui.contains(':') { ui } else { String::from_utf8(b64_any(&ui).ok_or("ss: bad base64")?)? };
                    (dec, hp.to_string())
                }
                None => {
                    let dec = String::from_utf8(b64_any(rest).ok_or("ss: bad base64")?)?;
                    let (ui, hp) = dec.rsplit_once('@').ok_or("ss: missing host")?;
                    (ui.to_string(), hp.to_string())
                }
            };
            let (method, password) = userinfo.split_once(':').ok_or("ss: missing method")?;
            let method = method.to_ascii_lowercase();
            let key_len = match method.as_str() {
                "2022-blake3-aes-128-gcm" => 16,
                "2022-blake3-aes-256-gcm" | "2022-blake3-chacha20-poly1305" => 32,
                "aes-128-gcm" | "aes-256-gcm" | "chacha20-poly1305" | "chacha20-ietf-poly1305" | "xchacha20-poly1305"
                | "xchacha20-ietf-poly1305" => 0,
                m => return Err(Error(format!("ss: unsupported method {m}"))),
            };
            // SS2022 keys are base64 of a fixed size; "server_key:user_key" for multi-user servers
            if key_len > 0 && !password.split(':').all(|k| b64_any(k).map(|b| b.len()) == Some(key_len)) {
                return Err("ss: invalid Shadowsocks 2022 key".into());
            }
            let (host, port) = split_host_port(&hp)?;
            let ob = json!({
                "protocol": "shadowsocks",
                "settings": {"servers": [{"address": host, "port": port, "method": method, "password": password}]}
            });
            Ok(Server { name, proto: scheme, host, port, outbound: Some(ob) })
        }
        "hysteria2" | "hy2" | "hysteria" | "tuic" | "wireguard" | "wg" | "socks" | "ssr" | "anytls" => {
            // not dialable by xray here, but valid to pass through to clients that support them
            let (host, port) = parse_url(rest).map(|u| (u.host, u.port)).unwrap_or_default();
            let name = rest.split_once('#').map(|(_, n)| pct_decode(n)).unwrap_or_default();
            Ok(Server { name, proto: scheme, host, port, outbound: None })
        }
        other => Err(Error(format!("unknown link type: {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vless_reality() {
        let pbk = crate::util::b64url(&[7u8; 32]);
        let s = parse(&format!("vless://11111111-2222-3333-4444-555555555555@1.2.3.4:443?type=tcp&security=reality&pbk={pbk}&sid=ab&sni=www.microsoft.com&fp=chrome&flow=xtls-rprx-vision#My%20Server")).unwrap();
        assert_eq!(s.name, "My Server");
        let ob = s.outbound.unwrap();
        assert_eq!(ob["settings"]["vnext"][0]["users"][0]["flow"], "xtls-rprx-vision");
        assert_eq!(ob["streamSettings"]["realitySettings"]["publicKey"], pbk.as_str());
        assert_eq!(ob["streamSettings"]["network"], "raw");
    }

    #[test]
    fn rejects_broken() {
        assert!(parse("vless://u@h:443?security=reality&pbk=AAAA&sid=01#x").is_err());
        assert!(parse(&format!("vless://u@h:443?security=reality&pbk={}&sid=xyz#x", crate::util::b64url(&[1u8; 32]))).is_err());
        assert!(parse(&format!("ss://{}@h:1#x", crate::util::b64(b"2022-blake3-aes-128-gcm:short"))).is_err());
        assert!(parse(&format!("ss://{}@h:1#x", crate::util::b64(b"rc4-md5:pw"))).is_err());
    }

    #[test]
    fn ss_both_forms() {
        let key = crate::util::b64(&[3u8; 16]);
        let a = parse(&format!("ss://{}@[2001:db8::1]:8388#x", crate::util::b64(format!("2022-blake3-aes-128-gcm:{key}").as_bytes()))).unwrap();
        assert_eq!(a.host, "2001:db8::1");
        assert_eq!(a.outbound.unwrap()["settings"]["servers"][0]["method"], "2022-blake3-aes-128-gcm");
        let b = parse(&format!("ss://{}#y", crate::util::b64(b"aes-256-gcm:pw@example.com:1234"))).unwrap();
        assert_eq!(b.port, 1234);
    }

    #[test]
    fn vmess_ws_tls() {
        let j = r#"{"v":"2","ps":"vm","add":"cdn.example.com","port":"443","id":"u","net":"ws","host":"h.example.com","path":"/p","tls":"tls","sni":"s.example.com"}"#;
        let s = parse(&format!("vmess://{}", crate::util::b64(j.as_bytes()))).unwrap();
        let st = &s.outbound.unwrap()["streamSettings"];
        assert_eq!(st["wsSettings"]["path"], "/p");
        assert_eq!(st["tlsSettings"]["serverName"], "s.example.com");
    }

    /// Every preset the panel offers: generated link -> parser -> the same parameters.
    #[test]
    fn roundtrip_presets() {
        let ctx = crate::setup::PresetCtx { sni: "www.example.com".into(), taken_ports: Default::default() };
        let u = crate::db::User {
            id: 1,
            name: "t".into(),
            uuid: "11111111-2222-3333-4444-555555555555".into(),
            secret: "c2VjcmV0LXNlY3JldC1zZWNyZXQ".into(),
            enabled: true,
            inbounds: vec![1],
            ..Default::default()
        };
        for kind in ["reality", "xhttp", "trojan-reality", "ss2022"] {
            let mut ib = crate::setup::preset(kind, &ctx).unwrap();
            ib.id = 1;
            let links = crate::links::user_links(&[ib.clone()], &u, "203.0.113.7", &Default::default());
            assert_eq!(links.len(), 1, "{kind}: no link");
            let srv = parse(&links[0].1).unwrap_or_else(|e| panic!("{kind}: {e} in {}", links[0].1));
            assert_eq!((srv.host.as_str(), srv.port), ("203.0.113.7", ib.port), "{kind}");
            let ob = srv.outbound.unwrap();
            let st = &ob["streamSettings"];
            if kind == "ss2022" {
                assert_eq!(ob["protocol"], "shadowsocks");
                assert_eq!(ob["settings"]["servers"][0]["method"], ib.settings["method"]);
                continue;
            }
            let rs = &ib.stream["realitySettings"];
            let r = &st["realitySettings"];
            assert_eq!(st["security"], "reality", "{kind}");
            assert_eq!(r["serverName"], rs["serverNames"][0], "{kind}");
            assert_eq!(r["publicKey"], ib.extra["publicKey"], "{kind}");
            assert!(rs["shortIds"].as_array().unwrap().contains(&r["shortId"]), "{kind}: shortId");
            match kind {
                "reality" => {
                    assert_eq!(ob["settings"]["vnext"][0]["users"][0]["id"], u.uuid.as_str());
                    assert_eq!(ob["settings"]["vnext"][0]["users"][0]["flow"], "xtls-rprx-vision");
                    assert_eq!(st["network"], "raw");
                }
                "xhttp" => {
                    assert_eq!(st["network"], "xhttp");
                    assert_eq!(st["xhttpSettings"]["path"], ib.stream["xhttpSettings"]["path"]);
                    assert_eq!(st["xhttpSettings"]["mode"], "auto");
                }
                _ => {
                    assert_eq!(ob["protocol"], "trojan");
                    assert!(!ob["settings"]["servers"][0]["password"].as_str().unwrap().is_empty());
                }
            }
        }
    }

    #[test]
    fn subscription_body() {
        let body = crate::util::b64(b"vless://a@h:1?type=tcp#a\ntrojan://p@h:2#b\n\n");
        assert_eq!(sub_links(body.as_bytes()).len(), 2);
        assert_eq!(sub_links(b"vless://a@h:1#a\r\nfoo\r\n").len(), 1);
    }
}
