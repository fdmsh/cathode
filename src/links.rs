//! Client links vless:// vmess:// trojan:// ss:// for any transport.

use crate::app::host_for_url;
use crate::db::{Inbound, User};
use crate::util::{b64, b64url, pct};
use crate::xray::config::{is_ss2022, ss_password};
use serde_json::{json, Value};

fn s<'a>(v: &'a Value, path: &[&str]) -> &'a str {
    let mut cur = v;
    for p in path {
        match cur.get(*p) {
            Some(x) => cur = x,
            None => return "",
        }
    }
    cur.as_str().unwrap_or("")
}

fn first(v: &Value, path: &[&str]) -> String {
    let mut cur = v;
    for p in path {
        match cur.get(*p) {
            Some(x) => cur = x,
            None => return String::new(),
        }
    }
    cur.as_array()
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

struct Params {
    net: String,
    sec: String,
    kv: Vec<(&'static str, String)>,
    // for vmess
    host: String,
    path: String,
    sni: String,
    fp: String,
    alpn: String,
    header: String,
}

fn stream_params(ib: &Inbound) -> Params {
    let st = &ib.stream;
    let ex = &ib.extra;
    let mut net = s(st, &["network"]).to_string();
    if net.is_empty() || net == "raw" {
        net = "tcp".into();
    }
    let mut sec = s(st, &["security"]).to_string();
    if sec.is_empty() {
        sec = "none".into();
    }
    // a link may advertise "outer" security (e.g. TLS at a CDN while the server is plain)
    if !s(ex, &["security"]).is_empty() {
        sec = s(ex, &["security"]).to_string();
    }
    let mut p = Params {
        net: net.clone(),
        sec: sec.clone(),
        kv: vec![],
        host: String::new(),
        path: String::new(),
        sni: String::new(),
        fp: String::new(),
        alpn: String::new(),
        header: "none".into(),
    };
    p.kv.push(("type", net.clone()));
    p.kv.push(("security", sec.clone()));

    match net.as_str() {
        "tcp" => {
            let hs = if st.get("rawSettings").is_some() { "rawSettings" } else { "tcpSettings" };
            if s(st, &[hs, "header", "type"]) == "http" {
                p.header = "http".into();
                p.kv.push(("headerType", "http".into()));
                p.path = first(st, &[hs, "header", "request", "path"]);
                p.host = first(st, &[hs, "header", "request", "headers", "Host"]);
            }
        }
        "ws" => {
            p.path = s(st, &["wsSettings", "path"]).to_string();
            p.host = s(st, &["wsSettings", "host"]).to_string();
            if p.host.is_empty() {
                p.host = s(st, &["wsSettings", "headers", "Host"]).to_string();
            }
        }
        "httpupgrade" => {
            p.path = s(st, &["httpupgradeSettings", "path"]).to_string();
            p.host = s(st, &["httpupgradeSettings", "host"]).to_string();
        }
        "xhttp" | "splithttp" => {
            let k = if st.get("xhttpSettings").is_some() { "xhttpSettings" } else { "splithttpSettings" };
            p.path = s(st, &[k, "path"]).to_string();
            p.host = s(st, &[k, "host"]).to_string();
            let mode = s(st, &[k, "mode"]);
            p.kv.push(("mode", if mode.is_empty() { "auto".into() } else { mode.into() }));
        }
        "grpc" => {
            let sn = s(st, &["grpcSettings", "serviceName"]).to_string();
            p.path = sn.clone();
            p.kv.push(("serviceName", sn));
            let multi = st.pointer("/grpcSettings/multiMode").and_then(Value::as_bool).unwrap_or(false);
            p.kv.push(("mode", if multi { "multi".into() } else { "gun".into() }));
            let a = s(st, &["grpcSettings", "authority"]);
            if !a.is_empty() {
                p.kv.push(("authority", a.into()));
            }
        }
        "kcp" | "mkcp" => {
            let seed = s(st, &["kcpSettings", "seed"]);
            if !seed.is_empty() {
                p.kv.push(("seed", seed.into()));
            }
            let h = s(st, &["kcpSettings", "header", "type"]);
            if !h.is_empty() {
                p.header = h.into();
                p.kv.push(("headerType", h.into()));
            }
        }
        _ => {}
    }
    if !s(ex, &["host_header"]).is_empty() {
        p.host = s(ex, &["host_header"]).to_string();
    }
    if !p.path.is_empty() && net != "grpc" {
        p.kv.push(("path", p.path.clone()));
    }
    if !p.host.is_empty() {
        p.kv.push(("host", p.host.clone()));
    }

    let fp_default = |x: &str| if x.is_empty() { "chrome".to_string() } else { x.to_string() };
    match sec.as_str() {
        "reality" => {
            let rs = &st["realitySettings"];
            p.sni = s(ex, &["sni"]).to_string();
            if p.sni.is_empty() {
                p.sni = first(rs, &["serverNames"]);
            }
            let mut pbk = s(ex, &["publicKey"]).to_string();
            if pbk.is_empty() {
                pbk = crate::setup::reality_public(s(rs, &["privateKey"])).unwrap_or_default();
            }
            p.fp = fp_default(s(ex, &["fp"]));
            p.kv.push(("pbk", pbk));
            p.kv.push(("sid", first(rs, &["shortIds"])));
            p.kv.push(("sni", p.sni.clone()));
            p.kv.push(("fp", p.fp.clone()));
            let spx = s(ex, &["spx"]);
            if !spx.is_empty() {
                p.kv.push(("spx", spx.into()));
            }
        }
        "tls" => {
            let ts = &st["tlsSettings"];
            p.sni = s(ex, &["sni"]).to_string();
            if p.sni.is_empty() {
                p.sni = s(ts, &["serverName"]).to_string();
            }
            p.fp = fp_default(if s(ex, &["fp"]).is_empty() { s(ts, &["fingerprint"]) } else { s(ex, &["fp"]) });
            p.alpn = ts
                .get("alpn")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","))
                .unwrap_or_default();
            if !p.sni.is_empty() {
                p.kv.push(("sni", p.sni.clone()));
            }
            p.kv.push(("fp", p.fp.clone()));
            if !p.alpn.is_empty() {
                p.kv.push(("alpn", p.alpn.clone()));
            }
        }
        _ => {}
    }
    p
}

fn query(kv: &[(&str, String)]) -> String {
    kv.iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{k}={}", pct(v)))
        .collect::<Vec<_>>()
        .join("&")
}

pub fn link_name(ib: &Inbound) -> String {
    if ib.remark.is_empty() {
        ib.tag.clone()
    } else {
        ib.remark.clone()
    }
}

/// A user's link for a specific inbound.
pub fn link(ib: &Inbound, u: &User, server_host: &str) -> Option<String> {
    let addr = match s(&ib.extra, &["host"]) {
        "" => server_host.to_string(),
        h => h.to_string(),
    };
    let addr = host_for_url(&addr);
    let port = ib.extra.get("port").and_then(Value::as_u64).filter(|p| *p > 0).unwrap_or(ib.port as u64);
    let name = pct(&link_name(ib));
    match ib.protocol.as_str() {
        "vless" => {
            let mut p = stream_params(ib);
            p.kv.insert(0, ("encryption", "none".into()));
            if !ib.flow().is_empty() {
                p.kv.push(("flow", ib.flow().into()));
            }
            Some(format!("vless://{}@{addr}:{port}?{}#{name}", u.uuid, query(&p.kv)))
        }
        "trojan" => {
            let p = stream_params(ib);
            Some(format!("trojan://{}@{addr}:{port}?{}#{name}", pct(&u.secret), query(&p.kv)))
        }
        "vmess" => {
            let p = stream_params(ib);
            let tls = if p.sec == "none" { "" } else { p.sec.as_str() };
            let mut j = json!({
                "v": "2", "ps": link_name(ib), "add": addr.trim_matches(|c| c == '[' || c == ']'),
                "port": port.to_string(), "id": u.uuid, "aid": "0", "scy": "auto",
                "net": p.net, "type": p.header, "host": p.host, "path": p.path,
                "tls": tls, "sni": p.sni, "alpn": p.alpn, "fp": p.fp
            });
            if p.sec == "reality" {
                for (k, v) in &p.kv {
                    if *k == "pbk" || *k == "sid" {
                        j[*k] = v.clone().into();
                    }
                }
            }
            Some(format!("vmess://{}", b64(j.to_string().as_bytes())))
        }
        "shadowsocks" => {
            let m = ib.ss_method();
            let pass = if is_ss2022(m) {
                format!("{}:{}", s(&ib.settings, &["password"]), ss_password(ib, u))
            } else {
                u.secret.clone()
            };
            let userinfo = b64url(format!("{m}:{pass}").as_bytes());
            let p = stream_params(ib);
            let q = if p.net == "tcp" && p.sec == "none" { String::new() } else { format!("?{}", query(&p.kv)) };
            Some(format!("ss://{userinfo}@{addr}:{port}{q}#{name}"))
        }
        _ => None,
    }
}

/// All of a user's links (for enabled inbounds).
/// A user's links. Inbounds on nodes use the node's address; inbounds on nodes missing
/// from `node_hosts` (disabled or removed) are skipped.
pub fn user_links(
    inbounds: &[Inbound],
    u: &User,
    server_host: &str,
    node_hosts: &std::collections::HashMap<i64, String>,
) -> Vec<(String, String)> {
    inbounds
        .iter()
        .filter(|ib| ib.enabled && u.inbounds.contains(&ib.id))
        .filter_map(|ib| {
            let host = if ib.node_id == 0 { server_host } else { node_hosts.get(&ib.node_id)?.as_str() };
            link(ib, u, host).map(|l| (link_name(ib), l))
        })
        .collect()
}
