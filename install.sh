#!/usr/bin/env bash
# pRAY — install on a fresh VPS with one command.
#
#   bash install.sh                 install / upgrade
#   bash install.sh --host 1.2.3.4  set the public address manually
#   bash install.sh --uninstall     remove (data in /var/lib/pray is kept)
#   bash install.sh --uninstall --purge   remove together with the data
#
# Options: --port N (panel port), --xray-version vX.Y.Z, --xray-zip FILE (offline),
#          --bin FILE (pray binary), --no-bbr, --no-firewall
set -euo pipefail

APP=pray
OPT=/opt/pray
DATA=/var/lib/pray
UNIT=/etc/systemd/system/pray.service

c_ok() { printf '\033[32m%s\033[0m\n' "$*"; }
c_info() { printf '\033[36m• %s\033[0m\n' "$*"; }
c_warn() { printf '\033[33m! %s\033[0m\n' "$*"; }
die() { printf '\033[31m✘ %s\033[0m\n' "$*" >&2; exit 1; }
trap 'printf "\033[31m✘ installation aborted: error on line %s (command: %s)\033[0m\n" "$LINENO" "$BASH_COMMAND" >&2' ERR

HOST="" PORT="" XRAY_VERSION="" XRAY_ZIP="" BIN="" BBR=1 FW=1 UNINSTALL=0 PURGE=0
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
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    *) die "unknown option: $1" ;;
  esac
  shift
done

[ "$(id -u)" = 0 ] || die "run as root: sudo bash $0"
command -v systemctl >/dev/null || die "systemd is required"

if [ "$UNINSTALL" = 1 ]; then
  systemctl disable --now pray 2>/dev/null || true
  rm -f "$UNIT" /usr/local/bin/pray
  systemctl daemon-reload || true
  rm -rf "$OPT"
  if [ "$PURGE" = 1 ]; then rm -rf "$DATA" /etc/sysctl.d/99-pray-bbr.conf; userdel pray 2>/dev/null || true; c_ok "pRAY removed together with its data"; else c_ok "pRAY removed. Data is kept in $DATA (to delete it: --uninstall --purge)"; fi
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
  for f in "$HERE/pray" "$HERE/dist/pray" "./pray"; do [ -f "$f" ] && BIN="$f" && break; done
fi
[ -n "$BIN" ] && [ -f "$BIN" ] || die "pray binary not found (put it next to this script or pass --bin)"
if ! "$BIN" version >/dev/null 2>&1; then die "binary $BIN does not run on this system (wrong architecture?)"; fi

UPGRADE=0
[ -f "$DATA/pray.db" ] && UPGRADE=1

id pray >/dev/null 2>&1 || useradd --system --home-dir "$DATA" --shell /usr/sbin/nologin pray 2>/dev/null || useradd -r -d "$DATA" -s /sbin/nologin pray
install -d -m 755 "$OPT" "$OPT/xray"
install -d -o pray -g pray -m 700 "$DATA"
systemctl stop pray 2>/dev/null || true
install -m 755 "$BIN" "$OPT/pray"
c_ok "✔ panel: $("$OPT/pray" version)"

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

# ---------- CLI wrapper (always runs as user pray so database ownership stays correct) ----------
cat > /usr/local/bin/pray <<'EOF'
#!/bin/sh
export PRAY_DATA=/var/lib/pray
if [ "$(id -u)" = 0 ]; then
  if command -v runuser >/dev/null 2>&1; then exec runuser -u pray -- /opt/pray/pray "$@"; fi
  exec su -s /bin/sh pray -c '/opt/pray/pray "$@"' -- sh "$@"
fi
exec /opt/pray/pray "$@"
EOF
chmod 755 /usr/local/bin/pray

# ---------- systemd ----------
cat > "$UNIT" <<EOF
[Unit]
Description=pRAY — Xray panel
After=network-online.target
Wants=network-online.target

[Service]
User=pray
Group=pray
Environment=PRAY_DATA=$DATA
ExecStart=$OPT/pray run --xray $OPT/xray/xray
Restart=always
RestartSec=3
StateDirectory=pray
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
    printf 'net.core.default_qdisc=fq\nnet.ipv4.tcp_congestion_control=bbr\n' > /etc/sysctl.d/99-pray-bbr.conf
    if sysctl -q -p /etc/sysctl.d/99-pray-bbr.conf >/dev/null 2>&1; then
      c_ok "✔ BBR enabled (faster TCP)"
    else
      rm -f /etc/sysctl.d/99-pray-bbr.conf; c_warn "could not enable BBR (virtualization without kernel access) — skipping"
    fi
  fi
fi

# ---------- initial setup ----------
if [ "$UPGRADE" = 0 ]; then
  args=(init --xray "$OPT/xray/xray")
  [ -n "$HOST" ] && args+=(--host "$HOST")
  [ -n "$PORT" ] && args+=(--port "$PORT")
  /usr/local/bin/pray "${args[@]}" | tee "$TMP/init.txt"
else
  c_info "existing installation found — upgrading without changing settings"
fi

# ---------- firewall ----------
if [ "$FW" = 1 ]; then
  PORTS="$(/usr/local/bin/pray ports 2>/dev/null || true)"
  if command -v ufw >/dev/null && ufw status 2>/dev/null | grep -q "Status: active"; then
    for p in $PORTS; do ufw allow "$p" >/dev/null 2>&1 || c_warn "ufw: failed to open port $p"; done; c_ok "✔ opened ports in ufw: $PORTS"
  elif command -v firewall-cmd >/dev/null && firewall-cmd --state >/dev/null 2>&1; then
    for p in $PORTS; do firewall-cmd -q --permanent --add-port="$p/tcp" || true; firewall-cmd -q --permanent --add-port="$p/udp" || true; done
    firewall-cmd -q --reload || c_warn "firewalld: failed to apply rules"; c_ok "✔ opened ports in firewalld: $PORTS"
  fi
fi

systemctl enable --now pray >/dev/null 2>&1 || true
sleep 2
if systemctl is-active --quiet pray; then
  c_ok "✔ pray service is running"
else
  c_warn "the service did not start, see: journalctl -u pray -n 50"
fi
if [ "$UPGRADE" = 1 ]; then /usr/local/bin/pray info; fi
echo
echo "Commands: pray info | pray reset-admin | systemctl restart pray | journalctl -u pray -f"
echo "Upgrade: put the new binary next to install.sh and run it again"
