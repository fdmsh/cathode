//! Сборка полного конфига xray из базы.

use super::api::Account;
use crate::db::{Inbound, User};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

/// Пользователь, загруженный в xray: email + теги inbound'ов + отпечаток учётных данных.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveUser {
    pub name: String,
    pub cred: String,
    pub tags: HashSet<String>,
}

pub type LiveMap = HashMap<i64, LiveUser>;

pub fn cred_fingerprint(u: &User) -> String {
    format!("{}|{}|{}", u.name, u.uuid, u.secret)
}

pub fn is_ss2022(method: &str) -> bool {
    method.starts_with("2022-")
}

pub fn ss2022_key_len(method: &str) -> usize {
    if method.contains("aes-128") {
        16
    } else {
        32
    }
}

/// Ключ пользователя для Shadowsocks 2022 выводится из его секрета.
pub fn ss2022_user_key(secret: &str, method: &str) -> String {
    let h = Sha256::digest(format!("pray-ss2022:{secret}").as_bytes());
    crate::util::b64(&h[..ss2022_key_len(method)])
}

pub fn ss_password(ib: &Inbound, u: &User) -> String {
    let m = ib.ss_method();
    if is_ss2022(m) {
        ss2022_user_key(&u.secret, m)
    } else {
        u.secret.clone()
    }
}

pub fn client_json(ib: &Inbound, u: &User) -> Value {
    match ib.protocol.as_str() {
        "vless" => {
            let mut c = json!({"id": u.uuid, "email": u.name});
            if !ib.flow().is_empty() {
                c["flow"] = ib.flow().into();
            }
            c
        }
        "vmess" => json!({"id": u.uuid, "email": u.name}),
        "trojan" => json!({"password": u.secret, "email": u.name}),
        "shadowsocks" => {
            let m = ib.ss_method();
            if is_ss2022(m) {
                json!({"password": ss_password(ib, u), "email": u.name})
            } else {
                json!({"password": u.secret, "method": m, "email": u.name})
            }
        }
        _ => json!({"email": u.name}),
    }
}

/// Аккаунт для горячего добавления через API. `buf` держит производный ключ SS2022.
pub fn account<'a>(ib: &'a Inbound, u: &'a User, buf: &'a mut String) -> Account<'a> {
    match ib.protocol.as_str() {
        "vless" => Account::Vless { id: &u.uuid, flow: ib.flow() },
        "vmess" => Account::Vmess { id: &u.uuid },
        "trojan" => Account::Trojan { password: &u.secret },
        _ => {
            let m = ib.ss_method();
            if is_ss2022(m) {
                *buf = ss_password(ib, u);
                let b: &'a String = buf;
                Account::Shadowsocks2022 { key: b.as_str() }
            } else {
                Account::Shadowsocks { password: &u.secret, method: m }
            }
        }
    }
}

const PRIVATE_NETS: &[&str] = &[
    "0.0.0.0/8", "10.0.0.0/8", "100.64.0.0/10", "127.0.0.0/8", "169.254.0.0/16", "172.16.0.0/12",
    "192.168.0.0/16", "198.18.0.0/15", "::1/128", "fc00::/7", "fe80::/10",
];

pub struct Opts<'a> {
    pub api_port: u16,
    pub loglevel: &'a str,
    pub block_private: bool,
    pub block_torrent: bool,
    pub custom_outbounds: Value,
    pub custom_rules: Value,
}

pub fn inbound_json(ib: &Inbound, clients: Vec<Value>) -> Value {
    let mut settings = if ib.settings.is_object() { ib.settings.clone() } else { json!({}) };
    settings["clients"] = Value::Array(clients);
    if ib.protocol == "vless" && settings.get("decryption").is_none() {
        settings["decryption"] = "none".into();
    }
    let mut o = json!({
        "tag": ib.tag,
        "port": ib.port,
        "protocol": ib.protocol,
        "settings": settings,
    });
    if !ib.listen.is_empty() {
        o["listen"] = ib.listen.clone().into();
    }
    if ib.stream.as_object().map(|m| !m.is_empty()).unwrap_or(false) {
        o["streamSettings"] = ib.stream.clone();
    }
    o["sniffing"] = if ib.sniffing.as_object().map(|m| !m.is_empty()).unwrap_or(false) {
        ib.sniffing.clone()
    } else {
        json!({"enabled": true, "destOverride": ["http", "tls", "quic"], "routeOnly": true})
    };
    o
}

/// Полный конфиг + карта загруженных пользователей.
pub fn build(inbounds: &[Inbound], users: &[(User, Vec<i64>)], o: &Opts) -> (Value, LiveMap) {
    let enabled: Vec<&Inbound> = inbounds.iter().filter(|i| i.enabled).collect();
    let by_id: HashMap<i64, &Inbound> = enabled.iter().map(|i| (i.id, *i)).collect();
    let mut clients: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut live = LiveMap::new();
    for (u, ibs) in users {
        let mut tags = HashSet::new();
        for id in ibs {
            if let Some(ib) = by_id.get(id) {
                clients.entry(*id).or_default().push(client_json(ib, u));
                tags.insert(ib.tag.clone());
            }
        }
        if !tags.is_empty() {
            live.insert(u.id, LiveUser { name: u.name.clone(), cred: cred_fingerprint(u), tags });
        }
    }

    let mut ins = vec![];
    for ib in &enabled {
        ins.push(inbound_json(ib, clients.remove(&ib.id).unwrap_or_default()));
    }

    let mut outbounds = vec![
        json!({"tag": "direct", "protocol": "freedom"}),
        json!({"tag": "block", "protocol": "blackhole"}),
    ];
    if let Some(arr) = o.custom_outbounds.as_array() {
        // свои outbound'ы: если тег совпадает с direct/block — заменяем
        for ob in arr {
            let tag = ob.get("tag").and_then(Value::as_str).unwrap_or("");
            if let Some(pos) = outbounds.iter().position(|x| x["tag"] == tag) {
                outbounds[pos] = ob.clone();
            } else {
                outbounds.push(ob.clone());
            }
        }
    }

    let mut rules = vec![];
    if let Some(arr) = o.custom_rules.as_array() {
        rules.extend(arr.iter().cloned());
    }
    if o.block_private {
        rules.push(json!({"type": "field", "ip": PRIVATE_NETS, "outboundTag": "block"}));
    }
    if o.block_torrent {
        rules.push(json!({"type": "field", "protocol": ["bittorrent"], "outboundTag": "block"}));
    }

    let cfg = json!({
        "log": {"loglevel": o.loglevel, "access": "none", "dnsLog": false},
        "api": {
            "tag": "api",
            "listen": format!("127.0.0.1:{}", o.api_port),
            "services": ["HandlerService", "StatsService", "LoggerService"]
        },
        "stats": {},
        "policy": {
            "levels": {"0": {
                "statsUserUplink": true, "statsUserDownlink": true, "statsUserOnline": true,
                "handshake": 4, "connIdle": 300
            }},
            "system": {
                "statsInboundUplink": true, "statsInboundDownlink": true,
                "statsOutboundUplink": true, "statsOutboundDownlink": true
            }
        },
        "inbounds": ins,
        "outbounds": outbounds,
        "routing": {"domainStrategy": "AsIs", "rules": rules}
    });
    (cfg, live)
}
