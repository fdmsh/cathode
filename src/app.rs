//! Общее состояние панели: настройки, синхронизация пользователей с xray, сбор статистики.

use crate::db::{Db, Inbound, User};
use crate::sys::Sampler;
use crate::util::{now, Result};
use crate::xray::config::{self, cred_fingerprint, LiveMap};
use crate::xray::Xray;
use crate::log;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::Duration;
use tokio::sync::Notify;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Settings {
    pub panel_listen: String,
    pub panel_port: u16,
    pub panel_path: String,
    /// self | custom | off
    pub panel_tls: String,
    pub tls_cert: String,
    pub tls_key: String,
    pub admin_user: String,
    /// Адрес сервера в ссылках (IP или домен)
    pub server_host: String,
    pub sub_path: String,
    /// Внешний адрес подписок, например https://sub.example.com — если пусто, http(s)://server_host:panel_port
    pub sub_base_url: String,
    pub sub_title: String,
    pub sub_update_hours: i64,
    pub sub_support_url: String,
    pub stats_interval: i64,
    pub block_private: bool,
    pub block_torrent: bool,
    pub xray_loglevel: String,
    pub xray_bin: String,
    pub custom_outbounds: String,
    pub custom_rules: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            panel_listen: "0.0.0.0".into(),
            panel_port: 2053,
            panel_path: "/panel/".into(),
            panel_tls: "self".into(),
            tls_cert: String::new(),
            tls_key: String::new(),
            admin_user: "admin".into(),
            server_host: String::new(),
            sub_path: "/sub/".into(),
            sub_base_url: String::new(),
            sub_title: "pRAY VPN".into(),
            sub_update_hours: 12,
            sub_support_url: String::new(),
            stats_interval: 10,
            block_private: true,
            block_torrent: false,
            xray_loglevel: "warning".into(),
            xray_bin: String::new(),
            custom_outbounds: String::new(),
            custom_rules: String::new(),
        }
    }
}

impl Settings {
    pub fn load(db: &Db) -> Settings {
        let kv = db.settings();
        let mut obj = serde_json::Map::new();
        let defaults = serde_json::to_value(Settings::default()).unwrap();
        for (k, def) in defaults.as_object().unwrap() {
            let v = match kv.get(k) {
                Some(s) => match def {
                    Value::String(_) => Value::String(s.clone()),
                    _ => serde_json::from_str(s).unwrap_or(def.clone()),
                },
                None => def.clone(),
            };
            obj.insert(k.clone(), v);
        }
        serde_json::from_value(Value::Object(obj)).unwrap_or_default()
    }

    pub fn save(&self, db: &Db) -> Result<()> {
        let v = serde_json::to_value(self)?;
        for (k, val) in v.as_object().unwrap() {
            let s = match val {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            db.set(k, &s)?;
        }
        Ok(())
    }

    pub fn normalize(&mut self) {
        fn norm(p: &str) -> String {
            let t = p.trim().trim_matches('/');
            if t.is_empty() {
                "/".into()
            } else {
                format!("/{t}/")
            }
        }
        self.panel_path = norm(&self.panel_path);
        self.sub_path = norm(&self.sub_path);
        if self.sub_path == "/" {
            self.sub_path = "/sub/".into();
        }
        self.sub_base_url = self.sub_base_url.trim().trim_end_matches('/').to_string();
        self.server_host = self.server_host.trim().to_string();
        self.stats_interval = self.stats_interval.clamp(2, 300);
        self.sub_update_hours = self.sub_update_hours.clamp(1, 168);
    }

    pub fn tls_on(&self) -> bool {
        self.panel_tls != "off"
    }

    /// Публичный адрес подписки пользователя.
    pub fn sub_url(&self, token: &str) -> String {
        let base = if !self.sub_base_url.is_empty() {
            self.sub_base_url.clone()
        } else {
            let scheme = if self.tls_on() { "https" } else { "http" };
            format!("{scheme}://{}:{}", host_for_url(&self.server_host), self.panel_port)
        };
        format!("{base}{}{token}", self.sub_path)
    }

    pub fn panel_url(&self) -> String {
        let scheme = if self.tls_on() { "https" } else { "http" };
        format!("{scheme}://{}:{}{}", host_for_url(&self.server_host), self.panel_port, self.panel_path)
    }
}

pub fn host_for_url(h: &str) -> String {
    if h.contains(':') && !h.starts_with('[') {
        format!("[{h}]")
    } else {
        h.to_string()
    }
}

pub struct App {
    pub db: Db,
    pub data_dir: PathBuf,
    pub xray: Xray,
    pub settings: RwLock<Settings>,
    /// Пользователи, загруженные сейчас в xray. Этот же мьютекс сериализует все изменения xray.
    pub live: tokio::sync::Mutex<LiveMap>,
    /// Онлайн: имя -> IP-адреса
    pub online: RwLock<HashMap<String, Vec<String>>>,
    pub sys: Mutex<Sampler>,
    pub login_fails: Mutex<HashMap<IpAddr, (u32, i64)>>,
    pub started_at: i64,
    /// Скорость проксируемого трафика, байт/с
    pub speed_up: AtomicI64,
    pub speed_down: AtomicI64,
    pub last_collect: AtomicI64,
    /// Сигнал перезапуска веб-сервера (смена порта/пути/TLS)
    pub web_restart: Notify,
}

impl App {
    pub fn new(db: Db, data_dir: PathBuf, xray: Xray) -> App {
        let settings = Settings::load(&db);
        App {
            db,
            data_dir,
            xray,
            settings: RwLock::new(settings),
            live: Default::default(),
            online: Default::default(),
            sys: Mutex::new(Sampler::new()),
            login_fails: Default::default(),
            started_at: now(),
            speed_up: AtomicI64::new(0),
            speed_down: AtomicI64::new(0),
            last_collect: AtomicI64::new(now()),
            web_restart: Notify::new(),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    fn opts(&self) -> (Settings, Value, Value) {
        let s = self.settings();
        let parse = |t: &str| -> Value {
            if t.trim().is_empty() {
                Value::Null
            } else {
                serde_json::from_str(t).unwrap_or(Value::Null)
            }
        };
        let o = parse(&s.custom_outbounds);
        let r = parse(&s.custom_rules);
        (s, o, r)
    }

    pub fn build_config(&self) -> Result<(Value, LiveMap)> {
        let inbounds = self.db.inbounds()?;
        let users = self.db.active_users_with_inbounds(now())?;
        let (s, co, cr) = self.opts();
        let o = config::Opts {
            api_port: self.xray.api_port,
            loglevel: &s.xray_loglevel,
            block_private: s.block_private,
            block_torrent: s.block_torrent,
            custom_outbounds: co,
            custom_rules: cr,
        };
        Ok(config::build(&inbounds, &users, &o))
    }

    /// Полная пересборка конфига и перезапуск xray (смена inbound'ов, настроек маршрутизации).
    pub async fn apply_all(&self) -> Result<()> {
        let mut live = self.live.lock().await;
        if let Err(e) = self.collect().await {
            log!("статистика перед перезапуском: {e}");
        }
        let (cfg, map) = self.build_config()?;
        self.xray.start(&cfg).await?;
        *live = map;
        Ok(())
    }

    /// Горячая синхронизация пользователей через API xray, без перезапуска.
    /// Сравнивает «что должно быть» (база) с «что загружено» и применяет разницу.
    pub async fn sync(&self) -> Result<()> {
        let mut live = self.live.lock().await;
        if !self.xray.status().running {
            return Ok(());
        }
        let inbounds: HashMap<i64, Inbound> = self
            .db
            .inbounds()?
            .into_iter()
            .filter(|i| i.enabled)
            .map(|i| (i.id, i))
            .collect();
        let by_tag: HashMap<&str, &Inbound> = inbounds.values().map(|i| (i.tag.as_str(), i)).collect();
        let users = self.db.active_users_with_inbounds(now())?;
        let mut desired: HashMap<i64, (&User, HashSet<String>)> = HashMap::new();
        for (u, ibs) in &users {
            let tags: HashSet<String> =
                ibs.iter().filter_map(|i| inbounds.get(i)).map(|i| i.tag.clone()).collect();
            if !tags.is_empty() {
                desired.insert(u.id, (u, tags));
            }
        }

        let api = &self.xray.api;
        let mut changed = 0usize;
        let res: Result<()> = async {
            // удаления
            let ids: Vec<i64> = live.keys().copied().collect();
            for id in ids {
                let lu = live.get(&id).unwrap().clone();
                let (keep, cred_same): (HashSet<String>, bool) = match desired.get(&id) {
                    Some((u, tags)) => (tags.clone(), cred_fingerprint(u) == lu.cred),
                    None => (HashSet::new(), false),
                };
                let mut left = lu.tags.clone();
                for tag in &lu.tags {
                    if !cred_same || !keep.contains(tag) {
                        api.remove_user(tag, &lu.name).await?;
                        left.remove(tag);
                        changed += 1;
                    }
                }
                if left.is_empty() {
                    live.remove(&id);
                } else {
                    live.get_mut(&id).unwrap().tags = left;
                }
            }
            // добавления
            for (id, (u, tags)) in &desired {
                let have: HashSet<String> = live.get(id).map(|l| l.tags.clone()).unwrap_or_default();
                for tag in tags.difference(&have) {
                    let ib = by_tag[tag.as_str()];
                    let mut buf = String::new();
                    let acc = config::account(ib, u, &mut buf);
                    api.add_user(tag, &u.name, &acc).await?;
                    changed += 1;
                    let e = live.entry(*id).or_insert_with(|| config::LiveUser {
                        name: u.name.clone(),
                        cred: cred_fingerprint(u),
                        tags: HashSet::new(),
                    });
                    e.tags.insert(tag.clone());
                }
            }
            Ok(())
        }
        .await;
        drop(live);
        if changed > 0 {
            log!("синхронизация: {changed} изменений применено без перезапуска xray");
        }
        if let Err(e) = res {
            log!("API xray недоступен ({e}), полная перезагрузка конфига");
            self.apply_all().await?;
        }
        Ok(())
    }

    /// Снять дельты трафика из xray и записать в базу.
    pub async fn collect(&self) -> Result<()> {
        if !self.xray.status().running {
            return Ok(());
        }
        let stats = self.xray.api.query_stats(true).await?;
        let mut users: HashMap<&str, (i64, i64)> = HashMap::new();
        let mut inbounds: HashMap<&str, (i64, i64)> = HashMap::new();
        for s in &stats {
            if s.value == 0 {
                continue;
            }
            let p: Vec<&str> = s.name.split(">>>").collect();
            if p.len() != 4 || p[2] != "traffic" {
                continue;
            }
            let m = match p[0] {
                "user" => &mut users,
                "inbound" => &mut inbounds,
                _ => continue,
            };
            let e = m.entry(p[1]).or_default();
            if p[3] == "uplink" {
                e.0 += s.value;
            } else {
                e.1 += s.value;
            }
        }
        let t = now();
        let dt = (t - self.last_collect.swap(t, Ordering::Relaxed)).max(1);
        let (tu, td) = inbounds.values().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        self.speed_up.store(tu / dt, Ordering::Relaxed);
        self.speed_down.store(td / dt, Ordering::Relaxed);
        if users.is_empty() && inbounds.is_empty() {
            return Ok(());
        }
        let u: Vec<(String, i64, i64)> = users.into_iter().map(|(k, v)| (k.to_string(), v.0, v.1)).collect();
        let i: Vec<(String, i64, i64)> = inbounds.into_iter().map(|(k, v)| (k.to_string(), v.0, v.1)).collect();
        self.db.add_traffic(&u, &i, t)?;
        Ok(())
    }

    pub fn is_online(&self, name: &str) -> bool {
        self.online.read().unwrap().contains_key(name)
    }

    pub fn online_ips(&self, name: &str) -> Vec<String> {
        self.online.read().unwrap().get(name).cloned().unwrap_or_default()
    }

    /// Фоновый цикл: статистика, онлайн, лимиты/сроки, периодический сброс.
    pub async fn stats_loop(self: std::sync::Arc<Self>) {
        let mut last_err = String::new();
        loop {
            let iv = self.settings().stats_interval.clamp(2, 300) as u64;
            tokio::time::sleep(Duration::from_secs(iv)).await;
            let mut err = String::new();
            if let Err(e) = self.collect().await {
                err = e.0;
            }
            if self.xray.status().running {
                match self.xray.api.online_users().await {
                    Ok(list) => {
                        let m: HashMap<String, Vec<String>> = list
                            .into_iter()
                            .map(|u| (u.email, u.ips.into_iter().map(|i| i.ip).collect()))
                            .collect();
                        *self.online.write().unwrap() = m;
                    }
                    Err(_) => {
                        // запасной вариант: онлайн = был трафик за последние 2 интервала
                        let t = now() - 2 * iv as i64;
                        let names: HashMap<String, Vec<String>> = self
                            .db
                            .conn()
                            .prepare_cached("SELECT name FROM users WHERE last_seen>=?1")
                            .and_then(|mut st| {
                                st.query_map([t], |r| r.get::<_, String>(0))
                                    .map(|it| it.flatten().map(|n| (n, vec![])).collect())
                            })
                            .unwrap_or_default();
                        *self.online.write().unwrap() = names;
                    }
                }
            } else {
                self.online.write().unwrap().clear();
            }
            match self.db.periodic_resets(now()) {
                Ok(ids) if !ids.is_empty() => log!("периодический сброс трафика: {} польз.", ids.len()),
                Err(e) => log!("сброс трафика: {e}"),
                _ => {}
            }
            // истёкшие/превысившие лимит отключаются, продлённые — подключаются
            if let Err(e) = self.sync().await {
                err = e.0;
            }
            // сразу после перезапуска xray API ещё поднимается — не шумим в логах
            let fresh = now() - self.xray.status().started_at < 5;
            if !err.is_empty() && err != last_err && !fresh {
                log!("статистика: {err}");
            }
            last_err = err;
        }
    }

    /// Автоперезапуск xray при падении (с нарастающей паузой).
    pub async fn watch_exits(self: std::sync::Arc<Self>, mut rx: tokio::sync::mpsc::UnboundedReceiver<()>) {
        let mut backoff = 1u64;
        let mut last = 0i64;
        while rx.recv().await.is_some() {
            if now() - last > 120 {
                backoff = 1;
            }
            last = now();
            tokio::time::sleep(Duration::from_secs(backoff)).await;
            backoff = (backoff * 2).min(60);
            if self.xray.status().running {
                continue;
            }
            log!("перезапуск xray после падения");
            if let Err(e) = self.apply_all().await {
                log!("не удалось перезапустить xray: {e}");
            }
        }
    }
}
