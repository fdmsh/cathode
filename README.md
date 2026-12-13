# Cathode — a fast panel for Xray

A lightweight management panel for [Xray-core](https://github.com/XTLS/Xray-core) in the spirit of 3x-ui / Marzban:
one static Rust binary, an embedded web UI, and setup that works out of the box.

*Why "Cathode": X-rays were discovered in 1895 in a cathode-ray tube, where they are born from cathode rays.*

![Dashboard](docs/screenshots/dashboard.png)

## What makes it fast

| | |
|---|---|
| Language / web stack | Rust, tokio + hyper (axum) — one of the fastest HTTP stacks |
| Add / disable / extend a user | **no xray restart** — done through the gRPC API, other users' connections stay up |
| Traffic accounting | one gRPC call for all counters, written to SQLite in one transaction |
| Web UI | ~25 KB gzipped, no frameworks, compressed once at startup and embedded in the binary |
| Installation | one binary + xray, no Python/Node/Docker required |
| Database | SQLite (WAL), a single file that is easy to back up |

## Performance

Release build measured on a low-end box: Intel Celeron N5105 (4 cores, 2 GHz), roughly a budget VPS.
The load generator (wrk, 64 connections, HTTPS) ran on the same machine.

| What | Result |
|---|---|
| Binary size | 6.5 MB (static, no dependencies); install archive 3.3 MB |
| Panel memory, idle | ~6.5 MB |
| Panel memory with 10,000 users | ~15 MB (up to ~22 MB after the load test) |
| Creating 1,000 users in one request + hot-adding them to xray | 0.55–1.0 s (22 batches in a row, up to 22,000 users; one batch took 11.6 s and could not be reproduced); xray was not restarted |
| Full config rebuild and xray restart with 10,000 users | 1.2–1.3 s |
| User list (page of 50 out of 10,000) | ~2.4 ms per request |
| Search across 10,000 users | ~9 ms |
| UI static assets (gzip) | 16–20k requests/s |
| Subscription link | ~7k requests/s |

## Features

- **Auto-setup**: on first run it detects the public IP, picks free ports, generates Reality keys,
  **tests from your server** which site works for camouflage (TLS 1.3 + HTTP/2 + X25519),
  creates a VLESS Reality inbound and the first user, and prints the subscription QR code right
  in the terminal.
- **One-click inbounds**: VLESS Reality (Vision), VLESS XHTTP Reality, Trojan Reality,
  Shadowsocks 2022, and "custom" (any protocol/transport as JSON: WS, gRPC, TLS…).
- **Users**: data limit, expiry (date / N days / "from first use"), automatic traffic reset
  (day/week/month), online status with IPs, notes, bulk actions, bulk creation, key re-issue.
- **Subscriptions**: base64 for v2rayN/v2rayNG/Hiddify/Happ/v2RayTun/Streisand/sing-box,
  `subscription-userinfo` headers (apps show traffic and expiry), and in a browser —
  a page with a QR code and one-tap import buttons.
- **Ready-made setups** (Routing page): "Foreign server", "Russia bridge → exit abroad",
  "Services via exit", "Simple and fast". One click creates the missing inbounds and rules.
- **Routing rules without JSON**: block ads, torrents, QUIC, the server's local networks;
  Russian sites direct or blocked; DNS over HTTPS.
- **Exit servers**: paste vless/vmess/trojan/ss links or a subscription URL, and send all
  traffic, everything except Russian sites, or only chosen services (AI, YouTube, Netflix,
  Telegram…) through them. Several exits are balanced by ping with automatic failover; a link
  xray can't load is left out with the reason shown, the rest keep working.
- **Third-party subscriptions**: refreshed on a schedule; use their servers as exits and/or
  add them to your users' subscriptions.
- **Nodes**: run xray on other servers from the same panel. Users are shared; traffic and
  online status are counted centrally. A node keeps working with its last config while the
  panel is down, and user changes reach it without restarting xray.
- **Telegram bot** for the admin: status, users (search, card, QR, +days/+GB, enable/disable,
  new keys), new-user wizard, inbounds, nodes, xray restart, backup; notifications when xray or
  a node goes down, a user runs out, someone fails to log in, plus a daily report.
- **Dashboard**: CPU, memory, disk, network, xray status, online users, 30-day traffic.
- **Security**: no default passwords (a random one is generated at install), secret panel path,
  HTTPS (self-signed certificate automatically, or your own), argon2id, brute-force protection
  (5 attempts → 15-minute pause), CSRF protection, the service runs **as a non-root user**.
- English and Russian UI, dark and light themes, works well on a phone.
- One-click database backup, xray log viewer, view of the generated config.

## Screenshots

Screenshots use demo data.

| | |
|---|---|
| ![Users](docs/screenshots/users.png) | ![User details](docs/screenshots/user.png) |
| Users | User: subscription QR and links |
| ![Inbounds](docs/screenshots/inbounds.png) | ![Add inbound](docs/screenshots/presets.png) |
| Inbounds | One-click inbound presets |
| ![Routing](docs/screenshots/routing.png) | ![Exit servers](docs/screenshots/exits.png) |
| Ready-made setups and routing rules | Exit servers: all traffic or chosen services |
| ![Nodes](docs/screenshots/nodes.png) | ![Add node](docs/screenshots/node-add.png) |
| Nodes | Adding a node: one command and a key |
| ![New user](docs/screenshots/user-form.png) | ![Settings](docs/screenshots/settings.png) |
| New user | Settings |
| ![Light theme](docs/screenshots/dashboard-light.png) | ![Subscription page](docs/screenshots/subscription.png) |
| Light theme | Subscription page in a browser |

<p align="center"><img src="docs/screenshots/mobile.png" width="300" alt="Mobile"></p>

## Installing on a VPS

You need x86_64 Linux with systemd and root access. The installer was tested in a clean
Ubuntu 22.04 container (with systemd replaced by a stub, so a real systemd start, BBR and
ufw/firewalld on a live VPS have not been verified yet). The script also supports Debian,
CentOS/Alma/Rocky/Fedora (dnf/yum) and Arch (pacman), but installation on those has not been tested.

Copy the archive to the server and run the installer:

```bash
scp dist/cathode-*-linux-amd64.tar.gz root@YOUR_IP:
ssh root@YOUR_IP
tar xzf cathode-*-linux-amd64.tar.gz && cd cathode && bash install.sh
```

The installer will:
1. download the latest xray-core from GitHub and verify its checksum;
2. create the `cathode` system user and the `cathode.service` unit;
3. enable BBR (faster TCP; skip with `--no-bbr`);
4. open the ports in ufw/firewalld if they are active;
5. run auto-setup and print the panel URL, login, password and the subscription QR code.

Then open the panel URL in a browser. The certificate is self-signed, so the browser will warn
you once: "Advanced → Proceed" (the connection is still encrypted).

Options: `--host 1.2.3.4` (your own address/domain), `--port 54321` (panel port),
`--xray-version v26.11.9`, `--xray-zip FILE` (no GitHub access), `--no-firewall`.

Upgrade: put the new binary next to `install.sh` and run it again (settings are kept).
Uninstall: `bash install.sh --uninstall` (data is kept) or `--uninstall --purge`.

### Adding a node

On the second server, with the same archive:

```bash
tar xzf cathode-*-linux-amd64.tar.gz && cd cathode && bash install.sh --node
```

It installs xray and the `cathode-node` service, opens the node's control port and prints a key
(`cathode-node:…`). In the panel: Nodes → Add node → paste the key. Then add inbounds to it
(Inbounds → Add → Server). The control channel is HTTPS with a token and a certificate pinned
by the panel; xray's own API stays on localhost. `cathode node-key` prints the key again.

### Telegram bot

1. Create a bot with @BotFather and copy its token.
2. Settings → Telegram bot: paste the token and your numeric Telegram ID (don't know it?
   message the bot, it replies with your ID), then "Save and send a test".
3. Send `/menu` to the bot.

If Telegram is blocked where the panel runs, turn on "Reach Telegram through the exit server".

### Connecting a client

1. Install an app: **Hiddify**, **v2rayNG** (Android), **Happ**, **v2RayTun**, **Streisand** (iOS), **v2rayN** (Windows).
2. In the panel: Users → click a user → scan the subscription QR code.
3. Tap Connect.

## Commands

```
cathode info          panel URL, login and the first user's subscription
cathode reset-admin   new admin password
cathode set panel_port=54321 panel_path=/secret/   change a setting (then systemctl restart cathode)
cathode sni-scan      test Reality camouflage sites from this server
cathode ports         panel and inbound ports
cathode node-key      (on a node) print the key for connecting it to a panel
systemctl restart cathode · journalctl -u cathode -f      (on a node: cathode-node)
```

## Docker

```bash
docker compose up -d --build
docker logs cathode          # URL, login and password
```

It uses `network_mode: host`; data is stored in `./data`.

## Building from source

Only Docker is needed (no Rust install required):

```bash
./build.sh release        # → dist/cathode (static musl x86_64 binary) and the install archive
./build.sh dev            # debug build → dist/cathode-dev
```

Or with Rust installed: `cargo build --release`.

## How it works

- `src/xray/api.rs` — gRPC client for the xray API (HandlerService/StatsService); the protobuf
  messages are written by hand from Xray-core's `.proto` files, so `protoc` is not needed to build.
- `src/app.rs` — the database is the single source of truth. User changes are applied hot:
  the panel compares who should be in xray with who is there now and adds/removes the
  difference through the API. Inbound changes (port, protocol, Reality) go through
  `xray run -test` and a restart; on error the change is rolled back.
- Every 10 seconds (configurable): traffic for all users in one request with counter reset,
  online users with IPs, removal of expired/over-limit users, periodic resets.
- If xray crashes, the panel restarts it from the current database (with increasing backoff).
- `src/routing.rs` — turns the routing settings and exit servers into xray outbounds, rules,
  a balancer and DNS; `src/linkparse.rs` checks pasted links before xray sees them.
- `src/node.rs` / `src/nodes.rs` — the node agent and the panel side: one supervisor task per
  node with its own lock and timeouts, so a slow or dead node never blocks the panel.
- `src/tgbot.rs` — the Telegram bot (long polling, plain HTTP client, no SDK).
- `src/web/` — axum: REST API, subscriptions, embedded static assets (gzip + ETag + immutable cache).
- `web/` — plain JS/CSS UI, no bundlers.
- `web/fonts/dot.woff2` — the dot-matrix display face: [Tiny5](https://github.com/Gissio/font_tiny5)
  with round pixels, subset to Latin and Cyrillic (4 KB), under the SIL Open Font License (`web/fonts/OFL.txt`).

Data: `/var/lib/cathode/cathode.db` (SQLite); the generated xray config is `/var/lib/cathode/xray.json`.

## Current limitations

- Inbound ports on a node are not opened in its firewall automatically (the installer opens
  only the node's control port).
- Nodes get the shared routing rules but not exit servers or the custom JSON (a node can't be
  chained through an exit yet).
- The Telegram bot is for admins only; there is no self-service bot for users yet.
- The prebuilt binary is x86_64 only; for ARM, build from source (`cargo build --release`
  on an ARM machine) or use Docker.
- Disabling a user blocks new connections; xray does not drop connections that are already open
  (same as other panels).
- The panel does not issue Let's Encrypt certificates yet — you can point it at your own certificate files.
