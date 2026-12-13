#!/usr/bin/env bash
# pRAY — установка на чистый VPS одной командой.
#
#   bash install.sh                 установка / обновление
#   bash install.sh --host 1.2.3.4  указать внешний адрес вручную
#   bash install.sh --uninstall     удалить (данные в /var/lib/pray сохраняются)
#   bash install.sh --uninstall --purge   удалить вместе с данными
#
# Опции: --port N (порт панели), --xray-version vX.Y.Z, --xray-zip FILE (офлайн),
#        --bin FILE (бинарник pray), --no-bbr, --no-firewall
set -euo pipefail

APP=pray
OPT=/opt/pray
DATA=/var/lib/pray
UNIT=/etc/systemd/system/pray.service

c_ok() { printf '\033[32m%s\033[0m\n' "$*"; }
c_info() { printf '\033[36m• %s\033[0m\n' "$*"; }
c_warn() { printf '\033[33m! %s\033[0m\n' "$*"; }
die() { printf '\033[31m✘ %s\033[0m\n' "$*" >&2; exit 1; }
trap 'printf "\033[31m✘ установка прервана: ошибка в строке %s (команда: %s)\033[0m\n" "$LINENO" "$BASH_COMMAND" >&2' ERR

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
    *) die "неизвестная опция: $1" ;;
  esac
  shift
done

[ "$(id -u)" = 0 ] || die "запустите от root: sudo bash $0"
command -v systemctl >/dev/null || die "нужен systemd"

if [ "$UNINSTALL" = 1 ]; then
  systemctl disable --now pray 2>/dev/null || true
  rm -f "$UNIT" /usr/local/bin/pray
  systemctl daemon-reload || true
  rm -rf "$OPT"
  if [ "$PURGE" = 1 ]; then rm -rf "$DATA" /etc/sysctl.d/99-pray-bbr.conf; userdel pray 2>/dev/null || true; c_ok "pRAY удалена вместе с данными"; else c_ok "pRAY удалена. Данные остались в $DATA (удалить: --uninstall --purge)"; fi
  exit 0
fi

case "$(uname -m)" in
  x86_64|amd64) XARCH=64 ;;
  aarch64|arm64) XARCH=arm64-v8a ;;
  *) die "архитектура $(uname -m) не поддерживается" ;;
esac

# ---------- зависимости ----------
need=""
for b in curl unzip; do command -v $b >/dev/null || need="$need $b"; done
if [ -n "$need" ]; then
  c_info "устанавливаю:$need"
  if command -v apt-get >/dev/null; then apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq $need
  elif command -v dnf >/dev/null; then dnf install -y -q $need
  elif command -v yum >/dev/null; then yum install -y -q $need
  elif command -v pacman >/dev/null; then pacman -Sy --noconfirm $need
  else die "установите вручную:$need"; fi
fi

# ---------- бинарник панели ----------
HERE="$(cd "$(dirname "$0")" && pwd)"
if [ -z "$BIN" ]; then
  for f in "$HERE/pray" "$HERE/dist/pray" "./pray"; do [ -f "$f" ] && BIN="$f" && break; done
fi
[ -n "$BIN" ] && [ -f "$BIN" ] || die "не найден бинарник pray (положите его рядом со скриптом или укажите --bin)"
if ! "$BIN" version >/dev/null 2>&1; then die "бинарник $BIN не запускается на этой системе (другая архитектура?)"; fi

UPGRADE=0
[ -f "$DATA/pray.db" ] && UPGRADE=1

id pray >/dev/null 2>&1 || useradd --system --home-dir "$DATA" --shell /usr/sbin/nologin pray 2>/dev/null || useradd -r -d "$DATA" -s /sbin/nologin pray
install -d -m 755 "$OPT" "$OPT/xray"
install -d -o pray -g pray -m 700 "$DATA"
systemctl stop pray 2>/dev/null || true
install -m 755 "$BIN" "$OPT/pray"
c_ok "✔ панель: $("$OPT/pray" version)"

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
    c_info "xray $XRAY_VERSION уже установлен"
  else
    URL="https://github.com/XTLS/Xray-core/releases/download/$XRAY_VERSION/Xray-linux-$XARCH.zip"
    c_info "скачиваю xray $XRAY_VERSION"
    curl -fL --retry 3 --max-time 180 -o "$TMP/xray.zip" "$URL" || die "не удалось скачать $URL (можно указать --xray-zip)"
    if curl -fsSL --max-time 30 -o "$TMP/xray.dgst" "$URL.dgst"; then
      want="$(grep -i 'SHA2-256' "$TMP/xray.dgst" | head -1 | awk '{print $2}')"
      got="$(sha256sum "$TMP/xray.zip" | awk '{print $1}')"
      [ -z "$want" ] || [ "$want" = "$got" ] || die "контрольная сумма xray не совпала"
      [ -z "$want" ] || c_ok "✔ контрольная сумма xray совпала"
    fi
  fi
fi
if [ -f "$TMP/xray.zip" ]; then
  unzip -qo "$TMP/xray.zip" -d "$TMP/x"
  install -m 755 "$TMP/x/xray" "$OPT/xray/xray"
  for f in geoip.dat geosite.dat; do [ -f "$TMP/x/$f" ] && install -m 644 "$TMP/x/$f" "$OPT/xray/$f"; done
fi
c_ok "✔ $("$OPT/xray/xray" version | head -1 | cut -d' ' -f1-2)"

# ---------- обёртка CLI (всегда от пользователя pray, чтобы не испортить права на базу) ----------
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
Description=pRAY — панель Xray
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
  # на LXC/OpenVZ ядро общее и sysctl недоступен — тогда просто пропускаем
  if [ "$(sysctl -n net.ipv4.tcp_congestion_control 2>/dev/null || true)" != bbr ] &&
     { grep -qw bbr /proc/sys/net/ipv4/tcp_available_congestion_control 2>/dev/null || modprobe tcp_bbr 2>/dev/null; }; then
    printf 'net.core.default_qdisc=fq\nnet.ipv4.tcp_congestion_control=bbr\n' > /etc/sysctl.d/99-pray-bbr.conf
    if sysctl -q -p /etc/sysctl.d/99-pray-bbr.conf >/dev/null 2>&1; then
      c_ok "✔ включён BBR (ускорение TCP)"
    else
      rm -f /etc/sysctl.d/99-pray-bbr.conf; c_warn "BBR включить не удалось (виртуализация без доступа к ядру) — пропускаю"
    fi
  fi
fi

# ---------- первичная настройка ----------
if [ "$UPGRADE" = 0 ]; then
  args=(init --xray "$OPT/xray/xray")
  [ -n "$HOST" ] && args+=(--host "$HOST")
  [ -n "$PORT" ] && args+=(--port "$PORT")
  /usr/local/bin/pray "${args[@]}" | tee "$TMP/init.txt"
else
  c_info "найдена существующая установка — обновление без изменения настроек"
fi

# ---------- firewall ----------
if [ "$FW" = 1 ]; then
  PORTS="$(/usr/local/bin/pray ports 2>/dev/null || true)"
  if command -v ufw >/dev/null && ufw status 2>/dev/null | grep -q "Status: active"; then
    for p in $PORTS; do ufw allow "$p" >/dev/null 2>&1 || c_warn "ufw: не удалось открыть порт $p"; done; c_ok "✔ открыты порты в ufw: $PORTS"
  elif command -v firewall-cmd >/dev/null && firewall-cmd --state >/dev/null 2>&1; then
    for p in $PORTS; do firewall-cmd -q --permanent --add-port="$p/tcp" || true; firewall-cmd -q --permanent --add-port="$p/udp" || true; done
    firewall-cmd -q --reload || c_warn "firewalld: не удалось применить правила"; c_ok "✔ открыты порты в firewalld: $PORTS"
  fi
fi

systemctl enable --now pray >/dev/null 2>&1 || true
sleep 2
if systemctl is-active --quiet pray; then
  c_ok "✔ служба pray запущена"
else
  c_warn "служба не запустилась, смотрите: journalctl -u pray -n 50"
fi
if [ "$UPGRADE" = 1 ]; then /usr/local/bin/pray info; fi
echo
echo "Команды: pray info | pray reset-admin | systemctl restart pray | journalctl -u pray -f"
echo "Обновление: положите новый бинарник рядом и снова запустите install.sh"
