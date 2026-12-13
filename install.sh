#!/usr/bin/env bash
# Cathode — install on a fresh VPS with one command.
#
#   bash install.sh                 install / upgrade
#   bash install.sh --host 1.2.3.4  set the public address manually
#   bash install.sh --uninstall     remove (data in /var/lib/cathode is kept)
#   bash install.sh --uninstall --purge   remove together with the data
#   bash install.sh --node          install as a NODE: xray managed by a Cathode panel
#                                   on another server (prints a key for the panel)
#
# Options: --port N (panel port, or node API port), --xray-version vX.Y.Z, --xray-zip FILE (offline),
#          --bin FILE (cathode binary), --no-bbr, --no-firewall
set -euo pipefail

APP=cathode
OPT=/opt/cathode
DATA=/var/lib/cathode
UNIT=/etc/systemd/system/cathode.service

c_ok() { printf '\033[32m%s\033[0m\n' "$*"; }
c_info() { printf '\033[36m• %s\033[0m\n' "$*"; }
c_warn() { printf '\033[33m! %s\033[0m\n' "$*"; }
die() { printf '\033[31m✘ %s\033[0m\n' "$*" >&2; exit 1; }
trap 'printf "\033[31m✘ installation aborted: error on line %s (command: %s)\033[0m\n" "$LINENO" "$BASH_COMMAND" >&2' ERR

HOST="" PORT="" XRAY_VERSION="" XRAY_ZIP="" BIN="" BBR=1 FW=1 UNINSTALL=0 PURGE=0 NODE=0
while [ $# -gt 0 ]; do
  case "$1" in
    --host) HOST="$2"; shift ;;
    --port) PORT="$2"; shift ;;
    --xray-version) XRAY_VERSION="$2"; shift ;;
    --xray-zip) XRAY_ZIP="$2"; shift ;;
    --bin) BIN="$2"; shift ;;
    --no-bbr) BBR=0 ;;
    --no-firewall) FW=0 ;;
    --uninstall) UNINSTALL=1 ;;
    --purge) PURGE=1 ;;
    --node) NODE=1 ;;
    -h|--help) sed -n '2,14p' "$0"; exit 0 ;;
    *) die "unknown option: $1" ;;
  esac
  shift
done

SVC=cathode OTHER=cathode-node
if [ "$NODE" = 1 ]; then
  DATA=/var/lib/cathode-node UNIT=/etc/systemd/system/cathode-node.service SVC=cathode-node OTHER=cathode
fi

[ "$(id -u)" = 0 ] || die "run as root: sudo bash $0"
command -v systemctl >/dev/null || die "systemd is required"

if [ "$UNINSTALL" = 1 ]; then
  systemctl disable --now "$SVC" 2>/dev/null || true
  rm -f "$UNIT"
  systemctl daemon-reload || true
  # the binary, xray and the CLI are shared with the other role, if it is installed here
  if [ ! -f "/etc/systemd/system/$OTHER.service" ]; then rm -rf "$OPT" /usr/local/bin/cathode; fi
  if [ "$PURGE" = 1 ]; then
    rm -rf "$DATA"
    if [ ! -f "/etc/systemd/system/$OTHER.service" ]; then rm -f /etc/sysctl.d/99-cathode-bbr.conf; userdel cathode 2>/dev/null || true; fi
    c_ok "Cathode ($SVC) removed together with its data"
  else c_ok "Cathode ($SVC) removed. Data is kept in $DATA (to delete it: --uninstall --purge)"; fi
  exit 0
fi

case "$(uname -m)" in
  x86_64|amd64) XARCH=64 ;;
  aarch64|arm64) XARCH=arm64-v8a ;;
  *) die "architecture $(uname -m) is not supported" ;;
esac

# ---------- dependencies ----------
need=""
for b in curl unzip; do command -v $b >/dev/null || need="$need $b"; done
if [ -n "$need" ]; then
  c_info "installing:$need"
  if command -v apt-get >/dev/null; then apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq $need
  elif command -v dnf >/dev/null; then dnf install -y -q $need
  elif command -v yum >/dev/null; then yum install -y -q $need
  elif command -v pacman >/dev/null; then pacman -Sy --noconfirm $need
  else die "please install manually:$need"; fi
fi

# ---------- panel binary ----------
HERE="$(cd "$(dirname "$0")" && pwd)"
if [ -z "$BIN" ]; then
  for f in "$HERE/cathode" "$HERE/dist/cathode" "./cathode"; do [ -f "$f" ] && BIN="$f" && break; done
fi
[ -n "$BIN" ] && [ -f "$BIN" ] || die "cathode binary not found (put it next to this script or pass --bin)"
if ! "$BIN" version >/dev/null 2>&1; then die "binary $BIN does not run on this system (wrong architecture?)"; fi

UPGRADE=0
[ -f "$DATA/cathode.db" ] && UPGRADE=1
[ "$NODE" = 1 ] && [ -f "$DATA/node.json" ] && UPGRADE=1

id cathode >/dev/null 2>&1 || useradd --system --home-dir "$DATA" --shell /usr/sbin/nologin cathode 2>/dev/null || useradd -r -d "$DATA" -s /sbin/nologin cathode
install -d -m 755 "$OPT" "$OPT/xray"
install -d -o cathode -g cathode -m 700 "$DATA"
systemctl stop "$SVC" 2>/dev/null || true
install -m 755 "$BIN" "$OPT/cathode"
c_ok "✔ panel: $("$OPT/cathode" version)"

# ---------- xray-core ----------
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
if [ -n "$XRAY_ZIP" ]; then
  cp "$XRAY_ZIP" "$TMP/xray.zip"
else
  if [ -z "$XRAY_VERSION" ]; then
    rel="$(curl -fsSL --max-time 15 https://api.github.com/repos/XTLS/Xray-core/releases/latest 2>/dev/null || true)"
    XRAY_VERSION="$(printf '%s' "$rel" | grep -m1 '"tag_name"' | cut -d'"' -f4 || true)"
    [ -n "$XRAY_VERSION" ] || XRAY_VERSION="v26.11.9"
  fi
  if [ -x "$OPT/xray/xray" ] && "$OPT/xray/xray" version 2>/dev/null | head -1 | grep -q "${XRAY_VERSION#v} "; then
    c_info "xray $XRAY_VERSION is already installed"
  else
    URL="https://github.com/XTLS/Xray-core/releases/download/$XRAY_VERSION/Xray-linux-$XARCH.zip"
    c_info "downloading xray $XRAY_VERSION"
    curl -fL --retry 3 --max-time 180 -o "$TMP/xray.zip" "$URL" || die "failed to download $URL (you can pass --xray-zip)"
    if curl -fsSL --max-time 30 -o "$TMP/xray.dgst" "$URL.dgst"; then
      want="$(grep -i 'SHA2-256' "$TMP/xray.dgst" | head -1 | awk '{print $2}')"
      got="$(sha256sum "$TMP/xray.zip" | awk '{print $1}')"
      [ -z "$want" ] || [ "$want" = "$got" ] || die "xray checksum mismatch"
      [ -z "$want" ] || c_ok "✔ xray checksum verified"
    fi
  fi
fi
if [ -f "$TMP/xray.zip" ]; then
  unzip -qo "$TMP/xray.zip" -d "$TMP/x"
  install -m 755 "$TMP/x/xray" "$OPT/xray/xray"
  for f in geoip.dat geosite.dat; do [ -f "$TMP/x/$f" ] && install -m 644 "$TMP/x/$f" "$OPT/xray/$f"; done
fi
c_ok "✔ $("$OPT/xray/xray" version | head -1 | cut -d' ' -f1-2)"

# ---------- CLI wrapper (always runs as user cathode so database ownership stays correct) ----------
cat > /usr/local/bin/cathode <<'EOF'
#!/bin/sh
export CATHODE_DATA=/var/lib/cathode
export CATHODE_NODE_DATA=/var/lib/cathode-node
if [ "$(id -u)" = 0 ]; then
  if command -v runuser >/dev/null 2>&1; then exec runuser -u cathode -- /opt/cathode/cathode "$@"; fi
  exec su -s /bin/sh cathode -c '/opt/cathode/cathode "$@"' -- sh "$@"
fi
exec /opt/cathode/cathode "$@"
EOF
chmod 755 /usr/local/bin/cathode

# ---------- systemd ----------
if [ "$NODE" = 1 ]; then
  DESC="Cathode node — xray managed by a Cathode panel"
  EXEC="$OPT/cathode node --data $DATA --xray $OPT/xray/xray"
else
  DESC="Cathode — Xray panel"
  EXEC="$OPT/cathode run --xray $OPT/xray/xray"
fi
cat > "$UNIT" <<EOF
[Unit]
Description=$DESC
After=network-online.target
Wants=network-online.target

[Service]
User=cathode
Group=cathode
Environment=CATHODE_DATA=$DATA
ExecStart=$EXEC
Restart=always
RestartSec=3
StateDirectory=$SVC
StateDirectoryMode=0700
AmbientCapabilities=CAP_NET_BIND_SERVICE CAP_NET_ADMIN
CapabilityBoundingSet=CAP_NET_BIND_SERVICE CAP_NET_ADMIN
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
PrivateTmp=true
ReadWritePaths=$DATA
LimitNOFILE=1048576

[Install]
WantedBy=multi-user.target
EOF
systemctl daemon-reload

# ---------- BBR ----------
if [ "$BBR" = 1 ]; then
  # on LXC/OpenVZ the kernel is shared and sysctl is unavailable — just skip it
  if [ "$(sysctl -n net.ipv4.tcp_congestion_control 2>/dev/null || true)" != bbr ] &&
     { grep -qw bbr /proc/sys/net/ipv4/tcp_available_congestion_control 2>/dev/null || modprobe tcp_bbr 2>/dev/null; }; then
    printf 'net.core.default_qdisc=fq\nnet.ipv4.tcp_congestion_control=bbr\n' > /etc/sysctl.d/99-cathode-bbr.conf
    if sysctl -q -p /etc/sysctl.d/99-cathode-bbr.conf >/dev/null 2>&1; then
      c_ok "✔ BBR enabled (faster TCP)"
    else
      rm -f /etc/sysctl.d/99-cathode-bbr.conf; c_warn "could not enable BBR (virtualization without kernel access) — skipping"
    fi
  fi
fi

# ---------- initial setup ----------
if [ "$NODE" = 1 ]; then
  # creates the node identity (token, certificate) on first run; keeps it on upgrades
  args=(node-key --data "$DATA")
  [ -n "$HOST" ] && args+=(--host "$HOST")
  [ -n "$PORT" ] && args+=(--port "$PORT")
  if [ -z "$HOST" ] && [ "$UPGRADE" = 0 ]; then
    ip="$(curl -fsS4 --max-time 8 https://api.ipify.org 2>/dev/null || curl -fsS4 --max-time 8 https://ifconfig.me 2>/dev/null || true)"
    [ -n "$ip" ] && args+=(--host "$ip")
  fi
  NODE_KEY="$(/usr/local/bin/cathode "${args[@]}")"
elif [ "$UPGRADE" = 0 ]; then
  args=(init --xray "$OPT/xray/xray")
  [ -n "$HOST" ] && args+=(--host "$HOST")
  [ -n "$PORT" ] && args+=(--port "$PORT")
  /usr/local/bin/cathode "${args[@]}" | tee "$TMP/init.txt"
else
  c_info "existing installation found — upgrading without changing settings"
fi

# ---------- firewall ----------
if [ "$FW" = 1 ]; then
  if [ "$NODE" = 1 ]; then
    PORTS="$(grep -o '"port": *[0-9]*' "$DATA/node.json" | grep -o '[0-9]*$' || true)"
  else
    PORTS="$(/usr/local/bin/cathode ports 2>/dev/null || true)"
  fi
  if command -v ufw >/dev/null && ufw status 2>/dev/null | grep -q "Status: active"; then
    for p in $PORTS; do ufw allow "$p" >/dev/null 2>&1 || c_warn "ufw: failed to open port $p"; done; c_ok "✔ opened ports in ufw: $PORTS"
  elif command -v firewall-cmd >/dev/null && firewall-cmd --state >/dev/null 2>&1; then
    for p in $PORTS; do firewall-cmd -q --permanent --add-port="$p/tcp" || true; firewall-cmd -q --permanent --add-port="$p/udp" || true; done
    firewall-cmd -q --reload || c_warn "firewalld: failed to apply rules"; c_ok "✔ opened ports in firewalld: $PORTS"
  fi
fi

systemctl enable --now "$SVC" >/dev/null 2>&1 || true
sleep 2
if systemctl is-active --quiet "$SVC"; then
  c_ok "✔ $SVC service is running"
else
  c_warn "the service did not start, see: journalctl -u $SVC -n 50"
fi
if [ "$NODE" = 1 ]; then
  echo
  c_ok "Node is ready. In the panel open Nodes → Add node and paste this key:"
  echo
  echo "$NODE_KEY"
  echo
  echo "Keep the key secret: it gives control over this node. Print it again: cathode node-key"
  echo "Inbound ports you create on this node must be open in the server's firewall."
  echo "Commands: cathode node-key | systemctl restart cathode-node | journalctl -u cathode-node -f"
  exit 0
fi
if [ "$UPGRADE" = 1 ]; then /usr/local/bin/cathode info; fi
echo
echo "Commands: cathode info | cathode reset-admin | systemctl restart cathode | journalctl -u cathode -f"
echo "Upgrade: put the new binary next to install.sh and run it again"
