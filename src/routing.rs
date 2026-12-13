//! Routing templates: structured rules instead of hand-written JSON, plus "exit" servers
//! (third-party subscriptions, pasted links) the server can send traffic through.

use crate::app::Settings;
use crate::db::Db;
use crate::linkparse;
use serde::Serialize;
use serde_json::{json, Value};

/// Services that can be sent through the exit. Tags were checked against the geo files
/// shipped with Xray-core; every generated config is still validated with `xray run -test`.
pub const SERVICES: &[(&str, &str, &[&str], &[&str])] = &[
    ("ai", "AI: ChatGPT, Claude, Gemini…", &["geosite:category-ai-!cn"], &[]),
    ("youtube", "YouTube", &["geosite:youtube"], &[]),
    ("google", "Google", &["geosite:google"], &[]),
    ("netflix", "Netflix", &["geosite:netflix"], &[]),
    ("spotify", "Spotify", &["geosite:spotify"], &[]),
    ("meta", "Instagram, Facebook, WhatsApp", &["geosite:instagram", "geosite:facebook", "geosite:whatsapp"], &[]),
    ("twitter", "X (Twitter)", &["geosite:twitter"], &[]),
    ("tiktok", "TikTok", &["geosite:tiktok"], &[]),
    ("discord", "Discord", &["geosite:discord"], &[]),
    ("telegram", "Telegram", &["geosite:telegram"], &["geoip:telegram"]),
    ("linkedin", "LinkedIn", &["geosite:linkedin"], &[]),
];

/// Russian sites by domain. IP-based matching is only used for connections to raw IPs:
/// resolving domains on a Russian server would turn blocked sites into RKN stub IPs (which
/// are Russian) and send them the wrong way.
const RU_DOMAINS: &[&str] = &["geosite:category-ru", "domain:ru", "domain:su", "domain:xn--p1ai"];
const RU_IPS: &[&str] = &["geoip:ru"];

pub const PRIVATE_NETS: &[&str] = &[
    "0.0.0.0/8", "10.0.0.0/8", "100.64.0.0/10", "127.0.0.0/8", "169.254.0.0/16", "172.16.0.0/12",
    "192.0.0.0/24", "192.168.0.0/16", "198.18.0.0/15", "::1/128", "fc00::/7", "fe80::/10",
];

/// A server traffic can exit through.
#[derive(Serialize, Clone, Debug)]
pub struct Exit {
    pub tag: String,
    pub source: String,
    pub name: String,
    pub proto: String,
    pub host: String,
    pub port: u16,
    #[serde(skip)]
    pub outbound: Value,
    /// identity of the server: its outbound without the tag
    #[serde(skip)]
    pub key: String,
}

/// Exit servers xray refused to load: key -> (name, error). They are left out of the config.
pub type Rejected = std::collections::HashMap<String, (String, String)>;

/// Exit candidates: enabled third-party subscriptions marked "use as exit" + pasted links.
/// Links to one of this server's own inbounds are skipped to avoid loops.
pub fn exits(db: &Db, s: &Settings, rejected: &Rejected) -> Vec<Exit> {
    let mut lines: Vec<(String, String)> = vec![];
    for l in s.exit_links.lines().map(str::trim).filter(|l| !l.is_empty()) {
        lines.push(("manual".into(), l.to_string()));
    }
    for e in db.ext_subs().unwrap_or_default() {
        if e.enabled && e.as_outbound {
            for l in e.link_list() {
                lines.push((e.name.clone(), l.to_string()));
            }
        }
    }
    let self_host = s.server_host.trim().to_lowercase();
    let own_ports: Vec<u16> = db.inbounds().unwrap_or_default().iter().map(|i| i.port).collect();
    let mut out: Vec<Exit> = vec![];
    let mut seen = std::collections::HashSet::new();
    for (source, l) in lines {
        let Ok(srv) = linkparse::parse(&l) else { continue };
        let Some(mut ob) = srv.outbound else { continue };
        let h = srv.host.to_lowercase();
        // providers put "info" entries like 127.0.0.1:1 or 0.0.0.0 into subscriptions
        let loopback = h == "localhost" || h == "0.0.0.0" || h == "::" || h.parse::<std::net::IpAddr>().map(|ip| ip.is_loopback()).unwrap_or(false);
        if loopback || (h == self_host && own_ports.contains(&srv.port)) {
            continue;
        }
        let key = ob.to_string();
        if rejected.contains_key(&key) || !seen.insert(key.clone()) {
            continue;
        }
        let tag = format!("exit-{}", out.len());
        ob["tag"] = tag.clone().into();
        out.push(Exit {
            tag,
            source,
            name: if srv.name.is_empty() { format!("{}:{}", srv.host, srv.port) } else { srv.name },
            proto: srv.proto,
            host: srv.host,
            port: srv.port,
            outbound: ob,
            key,
        });
        if out.len() >= 64 {
            break;
        }
    }
    out
}

/// Everything routing adds to the config.
#[derive(Default)]
pub struct Plan {
    pub inbounds: Vec<Value>,
    pub outbounds: Vec<Value>,
    pub rules: Vec<Value>,
    pub balancers: Vec<Value>,
    pub observatory: Option<Value>,
    pub dns: Option<Value>,
    pub freedom: Option<Value>,
}

/// `tg_port` > 0 adds a local tunnel to api.telegram.org:443 through the exit server.
pub fn plan(s: &Settings, exits: &[Exit], tg_port: u16) -> Plan {
    let mut p = Plan::default();
    // where "exit" traffic goes: a single server directly, several via a least-ping balancer
    let exit_target: Option<Value> = match exits.len() {
        0 => None,
        1 => Some(json!({"outboundTag": exits[0].tag})),
        _ => Some(json!({"balancerTag": "exit"})),
    };
    if !exits.is_empty() {
        p.outbounds.extend(exits.iter().map(|e| e.outbound.clone()));
        if exits.len() > 1 {
            p.balancers.push(json!({
                "tag": "exit",
                "selector": ["exit-"],
                "strategy": {"type": "leastPing"},
                "fallbackTag": exits[0].tag
            }));
            p.observatory = Some(json!({
                "subjectSelector": ["exit-"],
                "probeUrl": "https://www.gstatic.com/generate_204",
                "probeInterval": "1m",
                "enableConcurrency": true
            }));
        }
    }
    let rule = |extra: Value, target: Value| -> Value {
        let mut r = json!({"type": "field"});
        for (k, v) in extra.as_object().into_iter().flatten().chain(target.as_object().into_iter().flatten()) {
            r[k] = v.clone();
        }
        r
    };
    let block = json!({"outboundTag": "block"});
    let direct = json!({"outboundTag": "direct"});

    if let (true, Some(t)) = (tg_port > 0, &exit_target) {
        p.inbounds.push(json!({
            "tag": "tg-tunnel", "listen": "127.0.0.1", "port": tg_port, "protocol": "dokodemo-door",
            "settings": {"address": "api.telegram.org", "port": 443, "network": "tcp"}
        }));
        p.rules.push(rule(json!({"inboundTag": ["tg-tunnel"]}), t.clone()));
    }

    if s.block_private {
        p.rules.push(rule(json!({"ip": PRIVATE_NETS}), block.clone()));
    }
    if s.rt_block_ads {
        p.rules.push(rule(json!({"domain": ["geosite:category-ads-all"]}), block.clone()));
    }
    if s.block_torrent {
        p.rules.push(rule(json!({"protocol": ["bittorrent"]}), block.clone()));
    }
    if s.rt_block_quic {
        p.rules.push(rule(json!({"network": "udp", "port": "443"}), block.clone()));
    }
    let ru = if s.rt_exit == "except_ru" && s.rt_ru == "off" { "direct" } else { s.rt_ru.as_str() };
    let ru_target = match ru {
        "direct" => Some(direct.clone()),
        "block" => Some(block.clone()),
        _ => None,
    };
    if let Some(t) = ru_target {
        p.rules.push(rule(json!({"domain": RU_DOMAINS}), t.clone()));
        p.rules.push(rule(json!({"ip": RU_IPS}), t));
    }
    if let Some(t) = &exit_target {
        match s.rt_exit.as_str() {
            "services" => {
                let (mut dom, mut ips): (Vec<&str>, Vec<&str>) = (vec![], vec![]);
                for (k, _, d, i) in SERVICES {
                    if s.rt_exit_services.iter().any(|x| x == k) {
                        dom.extend_from_slice(d);
                        ips.extend_from_slice(i);
                    }
                }
                if !dom.is_empty() {
                    p.rules.push(rule(json!({"domain": dom}), t.clone()));
                }
                if !ips.is_empty() {
                    p.rules.push(rule(json!({"ip": ips}), t.clone()));
                }
            }
            "all" | "except_ru" => {
                p.rules.push(rule(json!({"network": "tcp,udp"}), t.clone()));
            }
            _ => {}
        }
    }
    if s.rt_dns == "doh" {
        p.dns = Some(json!({
            "servers": ["https://1.1.1.1/dns-query", "https://8.8.8.8/dns-query", "localhost"],
            "queryStrategy": "UseIP"
        }));
        // prefer IPv4: many VPS have no working IPv6, and picking an AAAA address there fails
        p.freedom = Some(json!({"domainStrategy": "UseIPv4v6"}));
    }
    p
}
