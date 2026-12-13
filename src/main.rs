//! Cathode — a fast, lightweight Xray management panel.

mod app;
mod db;
mod extsub;
mod http;
mod links;
mod node;
mod nodes;
mod png;
mod tgbot;
mod linkparse;
mod routing;
mod setup;
mod sys;
mod util;
mod web;
mod xray;

use app::{App, Settings};
use db::{Db, User};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use util::{rand_lower, rand_str, Result};

const HELP: &str = "Cathode — a fast panel for Xray

Usage: cathode [command] [options]

Commands:
  run            start the panel (default). Everything is set up automatically on first run
  init           initial setup (runs automatically on the first `run`)
  info           panel URL, login and the first user's subscription
  reset-admin    generate a new admin password
  set k=v ...    change a setting (panel_port, panel_path, server_host, sub_path, panel_tls ...)
  ports          panel and inbound ports (for the firewall)
  sni-scan [domains...]  test domains for Reality camouflage from this server
  node           run as a node: xray managed by a Cathode panel on another server
  node-key       print this node's connection key (paste it into the panel → Nodes)
  version        print version

Options:
  --data DIR       data directory (default: /var/lib/cathode as root, ./data otherwise;
                   or the CATHODE_DATA variable; for `node`: /var/lib/cathode-node, ./node-data)
  --host ADDR      public IP/domain of the server (detected automatically by default)
  --port N         panel port (random by default)
  --user NAME      admin login (init/reset-admin)
  --password P     admin password (init/reset-admin; random by default)
  --xray PATH      path to the xray binary
  --no-inbound     init without creating the default inbound
  --force          re-run init (overwrite panel settings)
";

#[derive(Default)]
struct Opts {
    cmd: String,
    rest: Vec<String>,
    data: Option<String>,
    host: Option<String>,
    port: Option<u16>,
    user: Option<String>,
    password: Option<String>,
    xray: Option<String>,
    no_inbound: bool,
    force: bool,
}

fn parse_args() -> Opts {
    let mut o = Opts::default();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--data" | "-d" => o.data = it.next(),
            "--host" => o.host = it.next(),
            "--port" => o.port = it.next().and_then(|p| p.parse().ok()),
            "--user" => o.user = it.next(),
            "--password" => o.password = it.next(),
            "--xray" => o.xray = it.next(),
            "--no-inbound" => o.no_inbound = true,
            "--force" => o.force = true,
            "-h" | "--help" => o.cmd = "help".into(),
            "-v" | "--version" => o.cmd = "version".into(),
            _ if o.cmd.is_empty() && !a.starts_with('-') => o.cmd = a,
            _ => o.rest.push(a),
        }
    }
    if o.cmd.is_empty() {
        o.cmd = "run".into();
    }
    o
}

fn node_dir(o: &Opts) -> PathBuf {
    if let Some(d) = &o.data {
        return d.into();
    }
    if let Ok(d) = std::env::var("CATHODE_NODE_DATA") {
        if !d.is_empty() {
            return d.into();
        }
    }
    if unsafe { libc::geteuid() } == 0 {
        "/var/lib/cathode-node".into()
    } else {
        "./node-data".into()
    }
}

fn data_dir(o: &Opts) -> PathBuf {
    if let Some(d) = &o.data {
        return d.into();
    }
    if let Ok(d) = std::env::var("CATHODE_DATA") {
        if !d.is_empty() {
            return d.into();
        }
    }
    if unsafe { libc::geteuid() } == 0 {
        "/var/lib/cathode".into()
    } else {
        "./data".into()
    }
}

fn open_db(dir: &std::path::Path) -> Result<Db> {
    std::fs::create_dir_all(dir)?;
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let db = Db::open(&dir.join("cathode.db"))?;
    xray::set_private(&dir.join("cathode.db"));
    Ok(db)
}

fn print_qr(text: &str) {
    if let Ok(code) = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::L) {
        let s = code
            .render::<qrcode::render::unicode::Dense1x2>()
            .dark_color(qrcode::render::unicode::Dense1x2::Light)
            .light_color(qrcode::render::unicode::Dense1x2::Dark)
            .quiet_zone(true)
            .build();
        println!("{s}");
    }
}

fn print_info(db: &Db, password: Option<&str>) {
    let s = Settings::load(db);
    let line = "─".repeat(60);
    println!("\n{line}");
    println!("  Cathode panel");
    println!("{line}");
    println!("  URL:      {}", s.panel_url());
    println!("  Login:    {}", s.admin_user);
    match password {
        Some(p) => println!("  Password: {p}"),
        None => println!("  Password: (hidden; get a new one with `cathode reset-admin`)"),
    }
    if s.tls_on() && s.panel_tls == "self" {
        println!("\n  The certificate is self-signed: your browser will warn you once —");
        println!("  click \"Advanced → Proceed\". The connection is still encrypted.");
    }
    let first_id = db
        .conn()
        .query_row("SELECT id FROM users ORDER BY id LIMIT 1", [], |r| r.get::<_, i64>(0))
        .ok();
    let first: Option<User> = first_id.and_then(|id| db.user(id).ok().flatten());
    if let Some(u) = first {
        let url = s.sub_url(&u.sub_token);
        println!("\n  Subscription for user \"{}\":\n  {url}\n", u.name);
        println!("  Scan the QR code in Hiddify / v2rayNG / Happ / v2RayTun / Streisand:");
        print_qr(&url);
    }
    println!("{line}\n");
}

async fn init(dir: &std::path::Path, o: &Opts) -> Result<()> {
    let db = open_db(dir)?;
    if db.get("initialized").is_some() && !o.force {
        println!("The panel is already set up ({}). To set it up again: cathode init --force", dir.display());
        print_info(&db, None);
        return Ok(());
    }
    println!("Setting up Cathode…");
    let mut s = Settings::default();
    s.server_host = match &o.host {
        Some(h) => h.clone(),
        None => {
            println!("  • detecting the public IP…");
            setup::public_ip().await.unwrap_or_else(|| "127.0.0.1".into())
        }
    };
    let mut taken: HashSet<u16> = db.inbounds()?.iter().map(|i| i.port).collect();
    s.panel_port = o.port.unwrap_or_else(|| setup::pick_port(&[], &taken));
    taken.insert(s.panel_port);
    s.panel_path = format!("/{}/", rand_str(12));
    s.sub_path = format!("/{}/", rand_lower(8));
    s.admin_user = o.user.clone().unwrap_or_else(|| "admin".into());
    if let Some(x) = &o.xray {
        s.xray_bin = x.clone();
    }
    let password = o.password.clone().unwrap_or_else(|| rand_str(16));
    db.set("admin_hash", &web::api::hash_password(&password))?;
    db.sessions_clear();
    s.save(&db)?;

    if db.inbounds()?.is_empty() && !o.no_inbound {
        println!("  • picking a camouflage site for Reality (checking TLS 1.3 / HTTP2 from this server)…");
        let sni = setup::best_sni().await;
        println!("    selected: {sni}");
        let ib = setup::preset("reality", &setup::PresetCtx { sni, taken_ports: taken })
            .ok_or("preset")?;
        println!("  • creating a VLESS Reality inbound on port {}", ib.port);
        db.insert_inbound(&ib)?;
    }
    let has_users: i64 = db.conn().query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?;
    if has_users == 0 && !o.no_inbound {
        let all: Vec<i64> = db.inbounds()?.iter().map(|i| i.id).collect();
        let u = User {
            name: "user1".into(),
            uuid: util::uuid(),
            secret: rand_str(20),
            sub_token: rand_str(24),
            enabled: true,
            inbounds: all,
            ..Default::default()
        };
        db.insert_user(&u)?;
        println!("  • created user user1");
    }
    db.set("initialized", &util::now().to_string())?;
    print_info(&db, Some(&password));
    Ok(())
}

async fn run(o: &Opts) -> Result<()> {
    let dir = data_dir(o);
    {
        let db = open_db(&dir)?;
        if db.get("initialized").is_none() {
            drop(db);
            init(&dir, o).await?;
        }
    }
    let dir = std::fs::canonicalize(&dir).unwrap_or(dir);
    let db = open_db(&dir)?;
    let s = Settings::load(&db);
    let explicit = o.xray.clone().unwrap_or(s.xray_bin.clone());
    let (bin, assets) = xray::locate(Some(&explicit)).unwrap_or_else(|| {
        let p = if explicit.is_empty() { "/usr/local/bin/xray".to_string() } else { explicit.clone() };
        (PathBuf::from(p), None)
    });
    if !bin.is_file() {
        log!("WARNING: xray not found ({}). Install it or pass --xray PATH", bin.display());
    }
    let api_port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let (x, exit_rx) = xray::Xray::new(bin, assets, &dir, api_port)?;
    log!("Cathode {} | xray {} ({})", env!("CARGO_PKG_VERSION"), x.version, x.bin.display());
    let app = Arc::new(App::new(db, dir, x));
    if let Err(e) = app.apply_all().await {
        log!("xray is not running: {e}");
    }
    tokio::spawn(app.clone().stats_loop());
    tokio::spawn(app.clone().watch_exits(exit_rx));
    tokio::spawn(extsub::refresh_loop(app.clone()));
    tokio::spawn(nodes::supervisor(app.clone()));
    tgbot::start(app.clone());
    tokio::spawn(web::serve(app.clone()));

    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
    log!("shutting down…");
    let _ = app.collect().await;
    app.xray.stop().await;
    Ok(())
}

fn reset_admin(o: &Opts) -> Result<()> {
    let db = open_db(&data_dir(o))?;
    let password = o.password.clone().unwrap_or_else(|| rand_str(16));
    db.set("admin_hash", &web::api::hash_password(&password))?;
    if let Some(u) = &o.user {
        db.set("admin_user", u)?;
    }
    db.sessions_clear();
    let s = Settings::load(&db);
    println!("Login:    {}\nPassword: {password}\nURL:      {}", s.admin_user, s.panel_url());
    Ok(())
}

fn set_cmd(o: &Opts) -> Result<()> {
    let db = open_db(&data_dir(o))?;
    let mut s = Settings::load(&db);
    let mut v = serde_json::to_value(&s)?;
    let mut changed: HashMap<String, String> = HashMap::new();
    for kv in &o.rest {
        let Some((k, val)) = kv.split_once('=') else {
            bail!("expected key=value, got: {kv}");
        };
        let Some(cur) = v.get(k) else {
            bail!("unknown setting: {k}");
        };
        v[k] = match cur {
            serde_json::Value::String(_) => val.into(),
            _ => serde_json::from_str(val).map_err(|_| util::Error(format!("{k}: invalid value")))?,
        };
        changed.insert(k.into(), val.into());
    }
    s = serde_json::from_value(v)?;
    s.normalize();
    s.save(&db)?;
    for (k, v) in changed {
        println!("{k} = {v}");
    }
    println!("Done. Restart the panel: systemctl restart cathode");
    Ok(())
}

#[tokio::main]
#[allow(deprecated)]
async fn main() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let o = parse_args();
    let res = match o.cmd.as_str() {
        "run" => run(&o).await,
        "node" => node::run(node_dir(&o), o.host.clone(), o.port, o.xray.clone()).await,
        "node-key" => node::load_or_init(&node_dir(&o), o.host.as_deref(), o.port).map(|(c, pin)| {
            println!("{}", node::key_of(&c, &pin).encode());
        }),
        "init" => init(&data_dir(&o), &o).await,
        "info" => open_db(&data_dir(&o)).map(|db| print_info(&db, None)),
        "reset-admin" => reset_admin(&o),
        "ports" => open_db(&data_dir(&o)).and_then(|db| {
            let s = Settings::load(&db);
            let mut ports = vec![s.panel_port];
            ports.extend(db.inbounds()?.iter().filter(|i| i.enabled && i.node_id == 0).map(|i| i.port));
            println!("{}", ports.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(" "));
            Ok(())
        }),
        "set" => set_cmd(&o),
        "sni-scan" => {
            let list: Vec<String> = if o.rest.is_empty() {
                setup::SNI_CANDIDATES.iter().map(|s| s.to_string()).collect()
            } else {
                o.rest.clone()
            };
            for r in setup::sni_scan(&list).await {
                println!(
                    "{} {:<28} {:>5} ms  TLS1.3:{} H2:{} X25519:{} {}",
                    if r.ok { "✔" } else { "✘" },
                    r.domain,
                    r.ms,
                    r.tls13 as u8,
                    r.h2 as u8,
                    r.x25519 as u8,
                    r.error
                );
            }
            Ok(())
        }
        "version" | "-v" | "--version" => {
            println!("cathode {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => {
            print!("{HELP}");
            Ok(())
        }
    };
    if let Err(e) = res {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}
