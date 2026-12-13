use crate::util::{now, Result};
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS inbounds(
  id INTEGER PRIMARY KEY,
  tag TEXT NOT NULL UNIQUE,
  remark TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1,
  protocol TEXT NOT NULL,
  listen TEXT NOT NULL DEFAULT '',
  port INTEGER NOT NULL,
  settings TEXT NOT NULL DEFAULT '{}',
  stream TEXT NOT NULL DEFAULT '{}',
  sniffing TEXT NOT NULL DEFAULT '{}',
  extra TEXT NOT NULL DEFAULT '{}',
  up INTEGER NOT NULL DEFAULT 0,
  down INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS users(
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  uuid TEXT NOT NULL,
  secret TEXT NOT NULL,
  sub_token TEXT NOT NULL UNIQUE,
  enabled INTEGER NOT NULL DEFAULT 1,
  limit_bytes INTEGER NOT NULL DEFAULT 0,
  up INTEGER NOT NULL DEFAULT 0,
  down INTEGER NOT NULL DEFAULT 0,
  expire_at INTEGER NOT NULL DEFAULT 0,
  hold_days INTEGER NOT NULL DEFAULT 0,
  reset_days INTEGER NOT NULL DEFAULT 0,
  next_reset_at INTEGER NOT NULL DEFAULT 0,
  note TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  last_seen INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS user_inbounds(
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  inbound_id INTEGER NOT NULL REFERENCES inbounds(id) ON DELETE CASCADE,
  PRIMARY KEY(user_id, inbound_id)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS user_inbounds_inb ON user_inbounds(inbound_id);
CREATE TABLE IF NOT EXISTS traffic_daily(day INTEGER PRIMARY KEY, up INTEGER NOT NULL DEFAULT 0, down INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS sessions(token TEXT PRIMARY KEY, expires INTEGER NOT NULL);
"#;

/// Schema changes after the first release. `PRAGMA user_version` = number of applied entries;
/// append only, never edit an entry that has shipped.
const MIGRATIONS: &[&str] = &[
    // 1: third-party subscriptions
    r#"CREATE TABLE ext_subs(
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  url TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1,
  as_outbound INTEGER NOT NULL DEFAULT 0,
  in_user_subs INTEGER NOT NULL DEFAULT 0,
  update_hours INTEGER NOT NULL DEFAULT 6,
  fetched_at INTEGER NOT NULL DEFAULT 0,
  error TEXT NOT NULL DEFAULT '',
  links TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL
);"#,
    // 2: nodes
    r#"CREATE TABLE nodes(
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  host TEXT NOT NULL,
  api_host TEXT NOT NULL,
  api_port INTEGER NOT NULL,
  token TEXT NOT NULL,
  pin TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL
);
ALTER TABLE inbounds ADD COLUMN node_id INTEGER NOT NULL DEFAULT 0;"#,
];

/// A server running `cathode node`, managed by this panel.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Node {
    pub id: i64,
    pub name: String,
    /// address put into client links
    pub host: String,
    pub api_host: String,
    pub api_port: u16,
    #[serde(skip_serializing)]
    pub token: String,
    #[serde(skip_serializing)]
    pub pin: String,
    #[serde(default = "t")]
    pub enabled: bool,
}

const NODE_COLS: &str = "id,name,host,api_host,api_port,token,pin,enabled";

fn node_row(r: &Row) -> rusqlite::Result<Node> {
    Ok(Node {
        id: r.get(0)?,
        name: r.get(1)?,
        host: r.get(2)?,
        api_host: r.get(3)?,
        api_port: r.get::<_, i64>(4)? as u16,
        token: r.get(5)?,
        pin: r.get(6)?,
        enabled: r.get::<_, i64>(7)? != 0,
    })
}

fn migrate(c: &mut Connection) -> Result<()> {
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(v.max(0) as usize) {
        let tx = c.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute_batch(&format!("PRAGMA user_version={}", i + 1))?;
        tx.commit()?;
    }
    Ok(())
}

fn t() -> bool {
    true
}

/// A third-party subscription: its servers can be used as the server's exit and/or
/// appended to users' subscriptions.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct ExtSub {
    pub id: i64,
    pub name: String,
    pub url: String,
    #[serde(default = "t")]
    pub enabled: bool,
    pub as_outbound: bool,
    pub in_user_subs: bool,
    pub update_hours: i64,
    pub fetched_at: i64,
    pub error: String,
    /// Last fetched links, one per line.
    pub links: String,
}

impl ExtSub {
    pub fn link_list(&self) -> Vec<&str> {
        self.links.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
    }
}

const EXT_COLS: &str = "id,name,url,enabled,as_outbound,in_user_subs,update_hours,fetched_at,error,links";

fn ext_row(r: &Row) -> rusqlite::Result<ExtSub> {
    Ok(ExtSub {
        id: r.get(0)?,
        name: r.get(1)?,
        url: r.get(2)?,
        enabled: r.get::<_, i64>(3)? != 0,
        as_outbound: r.get::<_, i64>(4)? != 0,
        in_user_subs: r.get::<_, i64>(5)? != 0,
        update_hours: r.get(6)?,
        fetched_at: r.get(7)?,
        error: r.get(8)?,
        links: r.get(9)?,
    })
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Inbound {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub remark: String,
    #[serde(default = "t")]
    pub enabled: bool,
    pub protocol: String,
    #[serde(default)]
    pub listen: String,
    pub port: u16,
    #[serde(default)]
    pub settings: Value,
    #[serde(default)]
    pub stream: Value,
    #[serde(default)]
    pub sniffing: Value,
    /// Client link parameters: publicKey, fp, spx, flow, host, port, sni
    #[serde(default)]
    pub extra: Value,
    #[serde(default)]
    pub up: i64,
    #[serde(default)]
    pub down: i64,
    /// 0 = this server, otherwise the node it runs on
    #[serde(default)]
    pub node_id: i64,
}

impl Inbound {
    pub fn flow(&self) -> &str {
        if self.protocol != "vless" {
            return "";
        }
        self.extra.get("flow").and_then(Value::as_str).unwrap_or("")
    }
    pub fn ss_method(&self) -> &str {
        self.settings.get("method").and_then(Value::as_str).unwrap_or("")
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct User {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub secret: String,
    #[serde(default)]
    pub sub_token: String,
    #[serde(default = "t")]
    pub enabled: bool,
    #[serde(default)]
    pub limit_bytes: i64,
    #[serde(default)]
    pub up: i64,
    #[serde(default)]
    pub down: i64,
    #[serde(default)]
    pub expire_at: i64,
    #[serde(default)]
    pub hold_days: i64,
    #[serde(default)]
    pub reset_days: i64,
    #[serde(default)]
    pub next_reset_at: i64,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_seen: i64,
    #[serde(default)]
    pub inbounds: Vec<i64>,
}

impl User {
    pub fn status(&self, now: i64) -> &'static str {
        if !self.enabled {
            "disabled"
        } else if self.expire_at > 0 && self.expire_at <= now {
            "expired"
        } else if self.limit_bytes > 0 && self.up + self.down >= self.limit_bytes {
            "limited"
        } else {
            "active"
        }
    }
}

const USER_COLS: &str = "id,name,uuid,secret,sub_token,enabled,limit_bytes,up,down,expire_at,hold_days,reset_days,next_reset_at,note,created_at,last_seen";
const INB_COLS: &str = "id,tag,remark,enabled,protocol,listen,port,settings,stream,sniffing,extra,up,down,node_id";

fn user_row(r: &Row) -> rusqlite::Result<User> {
    Ok(User {
        id: r.get(0)?,
        name: r.get(1)?,
        uuid: r.get(2)?,
        secret: r.get(3)?,
        sub_token: r.get(4)?,
        enabled: r.get::<_, i64>(5)? != 0,
        limit_bytes: r.get(6)?,
        up: r.get(7)?,
        down: r.get(8)?,
        expire_at: r.get(9)?,
        hold_days: r.get(10)?,
        reset_days: r.get(11)?,
        next_reset_at: r.get(12)?,
        note: r.get(13)?,
        created_at: r.get(14)?,
        last_seen: r.get(15)?,
        inbounds: vec![],
    })
}

fn json_col(r: &Row, i: usize) -> rusqlite::Result<Value> {
    let s: String = r.get(i)?;
    Ok(serde_json::from_str(&s).unwrap_or(Value::Object(Default::default())))
}

fn inbound_row(r: &Row) -> rusqlite::Result<Inbound> {
    Ok(Inbound {
        id: r.get(0)?,
        tag: r.get(1)?,
        remark: r.get(2)?,
        enabled: r.get::<_, i64>(3)? != 0,
        protocol: r.get(4)?,
        listen: r.get(5)?,
        port: r.get::<_, i64>(6)? as u16,
        settings: json_col(r, 7)?,
        stream: json_col(r, 8)?,
        sniffing: json_col(r, 9)?,
        extra: json_col(r, 10)?,
        up: r.get(11)?,
        down: r.get(12)?,
        node_id: r.get(13)?,
    })
}

/// SQL conditions for statuses (parameter ?1 = now)
const ACTIVE_SQL: &str =
    "enabled=1 AND (expire_at=0 OR expire_at>?1) AND (limit_bytes=0 OR up+down<limit_bytes)";

pub struct ListQuery {
    pub q: String,
    pub status: String,
    pub sort: String,
    pub offset: i64,
    pub limit: i64,
}

/// One write connection plus a pool of read connections (WAL: readers don't wait for the writer).
pub struct Db {
    /// bumped on every ext_subs change (cache invalidation)
    ext_gen: std::sync::atomic::AtomicU64,
    w: Mutex<Connection>,
    r: Vec<Mutex<Connection>>,
    rr: std::sync::atomic::AtomicUsize,
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        let c = Connection::open(path)?;
        c.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000; PRAGMA temp_store=MEMORY;",
        )?;
        c.execute_batch(SCHEMA)?;
        let mut c = c;
        migrate(&mut c)?;
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(2, 8);
        let mut r = Vec::with_capacity(n);
        for _ in 0..n {
            let rc = Connection::open_with_flags(
                path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            rc.execute_batch("PRAGMA busy_timeout=5000; PRAGMA temp_store=MEMORY;")?;
            r.push(Mutex::new(rc));
        }
        Ok(Db { ext_gen: Default::default(), w: Mutex::new(c), r, rr: Default::default() })
    }

    /// The write connection (also used for rare mixed operations).
    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.w.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A free read connection.
    fn read(&self) -> MutexGuard<'_, Connection> {
        for c in &self.r {
            if let Ok(g) = c.try_lock() {
                return g;
            }
        }
        let i = self.rr.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % self.r.len();
        self.r[i].lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---------- settings ----------
    pub fn get(&self, key: &str) -> Option<String> {
        self.read()
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn set(&self, key: &str, val: &str) -> Result<()> {
        self.conn().execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, val],
        )?;
        Ok(())
    }

    pub fn settings(&self) -> HashMap<String, String> {
        let c = self.read();
        let mut st = c.prepare_cached("SELECT key,value FROM settings").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(|it| it.flatten().collect())
            .unwrap_or_default()
    }

    // ---------- inbounds ----------
    pub fn inbounds(&self) -> Result<Vec<Inbound>> {
        let c = self.read();
        let mut st = c.prepare_cached(&format!("SELECT {INB_COLS} FROM inbounds ORDER BY id"))?;
        let v = st.query_map([], inbound_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    pub fn inbound(&self, id: i64) -> Result<Option<Inbound>> {
        let c = self.read();
        Ok(c.query_row(&format!("SELECT {INB_COLS} FROM inbounds WHERE id=?1"), [id], inbound_row)
            .optional()?)
    }

    pub fn insert_inbound(&self, i: &Inbound) -> Result<i64> {
        let c = self.conn();
        c.execute(
            "INSERT INTO inbounds(tag,remark,enabled,protocol,listen,port,settings,stream,sniffing,extra,created_at,node_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![i.tag, i.remark, i.enabled as i64, i.protocol, i.listen, i.port as i64,
                i.settings.to_string(), i.stream.to_string(), i.sniffing.to_string(), i.extra.to_string(), now(), i.node_id],
        )?;
        Ok(c.last_insert_rowid())
    }

    pub fn update_inbound(&self, i: &Inbound) -> Result<()> {
        self.conn().execute(
            "UPDATE inbounds SET tag=?1,remark=?2,enabled=?3,protocol=?4,listen=?5,port=?6,settings=?7,stream=?8,sniffing=?9,extra=?10 WHERE id=?11",
            params![i.tag, i.remark, i.enabled as i64, i.protocol, i.listen, i.port as i64,
                i.settings.to_string(), i.stream.to_string(), i.sniffing.to_string(), i.extra.to_string(), i.id],
        )?;
        Ok(())
    }

    pub fn delete_inbound(&self, id: i64) -> Result<()> {
        self.conn().execute("DELETE FROM inbounds WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn inbound_user_counts(&self) -> HashMap<i64, i64> {
        let c = self.read();
        let mut st = c
            .prepare_cached("SELECT inbound_id, COUNT(*) FROM user_inbounds GROUP BY inbound_id")
            .unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(|it| it.flatten().collect())
            .unwrap_or_default()
    }

    // ---------- users ----------
    fn load_inbound_ids(c: &Connection, u: &mut User) -> rusqlite::Result<()> {
        let mut st = c.prepare_cached("SELECT inbound_id FROM user_inbounds WHERE user_id=?1 ORDER BY inbound_id")?;
        u.inbounds = st.query_map([u.id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
        Ok(())
    }

    pub fn user(&self, id: i64) -> Result<Option<User>> {
        let c = self.read();
        let u = c
            .query_row(&format!("SELECT {USER_COLS} FROM users WHERE id=?1"), [id], user_row)
            .optional()?;
        match u {
            Some(mut u) => {
                Self::load_inbound_ids(&c, &mut u)?;
                Ok(Some(u))
            }
            None => Ok(None),
        }
    }

    pub fn user_by_token(&self, token: &str) -> Result<Option<User>> {
        let c = self.read();
        let u = c
            .query_row(&format!("SELECT {USER_COLS} FROM users WHERE sub_token=?1"), [token], user_row)
            .optional()?;
        match u {
            Some(mut u) => {
                Self::load_inbound_ids(&c, &mut u)?;
                Ok(Some(u))
            }
            None => Ok(None),
        }
    }

    pub fn name_exists(&self, name: &str, except_id: i64) -> bool {
        self.read()
            .query_row("SELECT 1 FROM users WHERE name=?1 AND id<>?2", params![name, except_id], |_| Ok(()))
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    /// Filtered, paginated list. `online` tells whether a name is online (for status=online).
    pub fn list_users(&self, q: &ListQuery, online: &dyn Fn(&str) -> bool) -> Result<(i64, Vec<User>)> {
        let n = now();
        let mut wh = vec!["1=1".to_string()];
        let mut args: Vec<rusqlite::types::Value> = vec![n.into()];
        if !q.q.is_empty() {
            args.push(format!("%{}%", q.q).into());
            wh.push(format!("(name LIKE ?{0} OR note LIKE ?{0} OR uuid LIKE ?{0})", args.len()));
        }
        match q.status.as_str() {
            "active" => wh.push(ACTIVE_SQL.into()),
            "disabled" => wh.push("enabled=0".into()),
            "expired" => wh.push("enabled=1 AND expire_at>0 AND expire_at<=?1".into()),
            "limited" => wh.push("enabled=1 AND limit_bytes>0 AND up+down>=limit_bytes".into()),
            _ => {}
        }
        let order = match q.sort.as_str() {
            "name" => "name COLLATE NOCASE ASC",
            "traffic" => "(up+down) DESC",
            "expire" => "CASE WHEN expire_at=0 THEN 1 ELSE 0 END, expire_at ASC",
            "seen" => "last_seen DESC",
            _ => "id DESC",
        };
        let filter = wh.join(" AND ");
        let c = self.read();
        let limit = q.limit.clamp(1, 1000);
        let offset = q.offset.max(0);
        let (total, mut page) = if q.status == "online" {
            // only the process memory knows who is online — filter after the query
            let sql = format!("SELECT {USER_COLS} FROM users WHERE {filter} AND ?1=?1 ORDER BY {order}");
            let mut st = c.prepare(&sql)?;
            let mut all: Vec<User> = st
                .query_map(params_from_iter(args.iter()), user_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            all.retain(|u| online(&u.name));
            let total = all.len() as i64;
            (total, all.into_iter().skip(offset as usize).take(limit as usize).collect::<Vec<_>>())
        } else {
            // everything else is done in SQL: COUNT + LIMIT/OFFSET, without reading the whole table
            let total: i64 = c.query_row(
                &format!("SELECT COUNT(*) FROM users WHERE {filter} AND ?1=?1"),
                params_from_iter(args.iter()),
                |r| r.get(0),
            )?;
            let mut a2 = args.clone();
            a2.push(limit.into());
            a2.push(offset.into());
            let sql = format!(
                "SELECT {USER_COLS} FROM users WHERE {filter} AND ?1=?1 ORDER BY {order} LIMIT ?{} OFFSET ?{}",
                a2.len() - 1,
                a2.len()
            );
            let mut st = c.prepare_cached(&sql)?;
            let page = st
                .query_map(params_from_iter(a2.iter()), user_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            (total, page)
        };
        for u in page.iter_mut() {
            Self::load_inbound_ids(&c, u)?;
        }
        Ok((total, page))
    }

    pub fn insert_user(&self, u: &User) -> Result<i64> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        tx.execute(
            "INSERT INTO users(name,uuid,secret,sub_token,enabled,limit_bytes,up,down,expire_at,hold_days,reset_days,next_reset_at,note,created_at,last_seen) VALUES(?1,?2,?3,?4,?5,?6,0,0,?7,?8,?9,?10,?11,?12,0)",
            params![u.name, u.uuid, u.secret, u.sub_token, u.enabled as i64, u.limit_bytes, u.expire_at,
                u.hold_days, u.reset_days, u.next_reset_at, u.note, now()],
        )?;
        let id = tx.last_insert_rowid();
        for ib in &u.inbounds {
            tx.execute("INSERT OR IGNORE INTO user_inbounds(user_id,inbound_id) VALUES(?1,?2)", params![id, ib])?;
        }
        tx.commit()?;
        Ok(id)
    }

    pub fn update_user(&self, u: &User) -> Result<()> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        tx.execute(
            "UPDATE users SET name=?1,uuid=?2,secret=?3,sub_token=?4,enabled=?5,limit_bytes=?6,up=?7,down=?8,expire_at=?9,hold_days=?10,reset_days=?11,next_reset_at=?12,note=?13 WHERE id=?14",
            params![u.name, u.uuid, u.secret, u.sub_token, u.enabled as i64, u.limit_bytes, u.up, u.down,
                u.expire_at, u.hold_days, u.reset_days, u.next_reset_at, u.note, u.id],
        )?;
        tx.execute("DELETE FROM user_inbounds WHERE user_id=?1", [u.id])?;
        for ib in &u.inbounds {
            tx.execute("INSERT OR IGNORE INTO user_inbounds(user_id,inbound_id) VALUES(?1,?2)", params![u.id, ib])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_user(&self, id: i64) -> Result<()> {
        self.conn().execute("DELETE FROM users WHERE id=?1", [id])?;
        Ok(())
    }

    /// All users that should be in xray right now: id -> (user, inbound ids)
    pub fn active_users_with_inbounds(&self, now: i64) -> Result<Vec<(User, Vec<i64>)>> {
        let c = self.read();
        let mut st = c.prepare_cached(&format!(
            "SELECT {USER_COLS} FROM users WHERE {ACTIVE_SQL} ORDER BY id"
        ))?;
        let users = st.query_map([now], user_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut links: HashMap<i64, Vec<i64>> = HashMap::new();
        let mut st2 = c.prepare_cached(
            "SELECT ui.user_id, ui.inbound_id FROM user_inbounds ui JOIN inbounds i ON i.id=ui.inbound_id WHERE i.enabled=1",
        )?;
        for row in st2.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (u, i) = row?;
            links.entry(u).or_default().push(i);
        }
        Ok(users
            .into_iter()
            .map(|u| {
                let ibs = links.remove(&u.id).unwrap_or_default();
                (u, ibs)
            })
            .collect())
    }

    pub fn user_counts(&self, now: i64) -> (i64, i64, i64, i64, i64) {
        let c = self.read();
        c.query_row(
            "SELECT COUNT(*),
               COALESCE(SUM(CASE WHEN enabled=1 AND (expire_at=0 OR expire_at>?1) AND (limit_bytes=0 OR up+down<limit_bytes) THEN 1 ELSE 0 END),0),
               COALESCE(SUM(CASE WHEN enabled=0 THEN 1 ELSE 0 END),0),
               COALESCE(SUM(CASE WHEN enabled=1 AND expire_at>0 AND expire_at<=?1 THEN 1 ELSE 0 END),0),
               COALESCE(SUM(CASE WHEN enabled=1 AND limit_bytes>0 AND up+down>=limit_bytes THEN 1 ELSE 0 END),0)
             FROM users",
            [now],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap_or((0, 0, 0, 0, 0))
    }

    /// Store accumulated traffic in a single transaction.
    pub fn add_traffic(
        &self,
        users: &[(String, i64, i64)],
        inbounds: &[(String, i64, i64)],
        now: i64,
    ) -> Result<()> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        let (mut tu, mut td) = (0i64, 0i64);
        {
            let mut st = tx.prepare_cached(
                "UPDATE users SET up=up+?1, down=down+?2, last_seen=?3,
                   expire_at=CASE WHEN hold_days>0 AND expire_at=0 THEN ?3+hold_days*86400 ELSE expire_at END,
                   hold_days=CASE WHEN hold_days>0 AND expire_at=0 THEN 0 ELSE hold_days END
                 WHERE name=?4",
            )?;
            for (name, up, down) in users {
                st.execute(params![up, down, now, name])?;
            }
            let mut st = tx.prepare_cached("UPDATE inbounds SET up=up+?1, down=down+?2 WHERE tag=?3")?;
            for (tag, up, down) in inbounds {
                st.execute(params![up, down, tag])?;
                tu += up;
                td += down;
            }
        }
        if tu + td > 0 {
            tx.execute(
                "INSERT INTO traffic_daily(day,up,down) VALUES(?1,?2,?3) ON CONFLICT(day) DO UPDATE SET up=up+excluded.up, down=down+excluded.down",
                params![now / 86400, tu, td],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Periodic traffic reset. Returns the ids of the users that were reset.
    pub fn periodic_resets(&self, now: i64) -> Result<Vec<i64>> {
        let c = self.conn();
        let mut st = c.prepare_cached(
            "UPDATE users SET up=0, down=0,
               next_reset_at = next_reset_at + ((?1 - next_reset_at) / (reset_days*86400) + 1) * reset_days*86400
             WHERE reset_days>0 AND next_reset_at>0 AND next_reset_at<=?1 RETURNING id",
        )?;
        let ids = st.query_map([now], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
        Ok(ids)
    }

    pub fn traffic_days(&self, days: i64) -> Vec<(i64, i64, i64)> {
        let c = self.read();
        let from = now() / 86400 - days + 1;
        let mut st = c
            .prepare_cached("SELECT day,up,down FROM traffic_daily WHERE day>=?1 ORDER BY day")
            .unwrap();
        st.query_map([from], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map(|it| it.flatten().collect())
            .unwrap_or_default()
    }

    pub fn traffic_total(&self) -> (i64, i64) {
        self.read()
            .query_row("SELECT COALESCE(SUM(up),0), COALESCE(SUM(down),0) FROM traffic_daily", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap_or((0, 0))
    }

    // ---------- sessions ----------
    pub fn session_add(&self, token_hash: &str, expires: i64) -> Result<()> {
        let c = self.conn();
        c.execute("DELETE FROM sessions WHERE expires<?1", [now()])?;
        c.execute("INSERT OR REPLACE INTO sessions(token,expires) VALUES(?1,?2)", params![token_hash, expires])?;
        Ok(())
    }

    pub fn session_valid(&self, token_hash: &str) -> bool {
        self.read()
            .query_row("SELECT expires FROM sessions WHERE token=?1", [token_hash], |r| r.get::<_, i64>(0))
            .optional()
            .ok()
            .flatten()
            .map(|e| e > now())
            .unwrap_or(false)
    }

    pub fn session_del(&self, token_hash: &str) {
        let _ = self.conn().execute("DELETE FROM sessions WHERE token=?1", [token_hash]);
    }

    pub fn sessions_clear(&self) {
        let _ = self.conn().execute("DELETE FROM sessions", []);
    }

    // ---------- nodes ----------
    pub fn nodes(&self) -> Result<Vec<Node>> {
        let c = self.read();
        let mut st = c.prepare_cached(&format!("SELECT {NODE_COLS} FROM nodes ORDER BY id"))?;
        let v = st.query_map([], node_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    pub fn node(&self, id: i64) -> Result<Option<Node>> {
        let c = self.read();
        Ok(c.query_row(&format!("SELECT {NODE_COLS} FROM nodes WHERE id=?1"), [id], node_row).optional()?)
    }

    pub fn save_node(&self, n: &Node) -> Result<i64> {
        let c = self.conn();
        if n.id == 0 {
            c.execute(
                "INSERT INTO nodes(name,host,api_host,api_port,token,pin,enabled,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![n.name, n.host, n.api_host, n.api_port as i64, n.token, n.pin, n.enabled as i64, now()],
            )?;
            Ok(c.last_insert_rowid())
        } else {
            c.execute(
                "UPDATE nodes SET name=?2,host=?3,api_host=?4,api_port=?5,token=?6,pin=?7,enabled=?8 WHERE id=?1",
                params![n.id, n.name, n.host, n.api_host, n.api_port as i64, n.token, n.pin, n.enabled as i64],
            )?;
            Ok(n.id)
        }
    }

    pub fn delete_node(&self, id: i64) -> Result<()> {
        self.conn().execute("DELETE FROM nodes WHERE id=?1", [id])?;
        Ok(())
    }

    // ---------- third-party subscriptions ----------
    pub fn ext_gen(&self) -> u64 {
        self.ext_gen.load(std::sync::atomic::Ordering::Acquire)
    }

    fn ext_changed(&self) {
        self.ext_gen.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    }

    pub fn ext_subs(&self) -> Result<Vec<ExtSub>> {
        let c = self.read();
        let mut st = c.prepare_cached(&format!("SELECT {EXT_COLS} FROM ext_subs ORDER BY id"))?;
        let v = st.query_map([], ext_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    pub fn ext_sub(&self, id: i64) -> Result<Option<ExtSub>> {
        let c = self.read();
        Ok(c.query_row(&format!("SELECT {EXT_COLS} FROM ext_subs WHERE id=?1"), [id], ext_row).optional()?)
    }

    pub fn save_ext_sub(&self, e: &ExtSub) -> Result<i64> {
        let c = self.conn();
        if e.id == 0 {
            c.execute(
                "INSERT INTO ext_subs(name,url,enabled,as_outbound,in_user_subs,update_hours,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![e.name, e.url, e.enabled as i64, e.as_outbound as i64, e.in_user_subs as i64, e.update_hours, now()],
            )?;
            let id = c.last_insert_rowid();
            drop(c);
            self.ext_changed();
            Ok(id)
        } else {
            c.execute(
                "UPDATE ext_subs SET name=?2,url=?3,enabled=?4,as_outbound=?5,in_user_subs=?6,update_hours=?7 WHERE id=?1",
                params![e.id, e.name, e.url, e.enabled as i64, e.as_outbound as i64, e.in_user_subs as i64, e.update_hours],
            )?;
            drop(c);
            self.ext_changed();
            Ok(e.id)
        }
    }

    pub fn set_ext_sub_fetch(&self, id: i64, links: Option<&str>, error: &str) -> Result<()> {
        let c = self.conn();
        match links {
            Some(l) => c.execute(
                "UPDATE ext_subs SET links=?2, error=?3, fetched_at=?4 WHERE id=?1",
                params![id, l, error, now()],
            )?,
            None => c.execute("UPDATE ext_subs SET error=?2, fetched_at=?3 WHERE id=?1", params![id, error, now()])?,
        };
        drop(c);
        self.ext_changed();
        Ok(())
    }

    pub fn delete_ext_sub(&self, id: i64) -> Result<()> {
        self.conn().execute("DELETE FROM ext_subs WHERE id=?1", [id])?;
        self.ext_changed();
        Ok(())
    }

    /// Backup: a consistent snapshot of the database into a file.
    pub fn backup_to(&self, path: &Path) -> Result<()> {
        let _ = std::fs::remove_file(path);
        self.conn()
            .execute("VACUUM INTO ?1", [path.to_string_lossy().as_ref()])?;
        Ok(())
    }
}
