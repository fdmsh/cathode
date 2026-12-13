#!/usr/bin/env bash
# Builds a static (musl) binary inside Docker — nothing needs to be installed on the host.
# Usage: ./build.sh [check|dev|release]
#   release → dist/cathode and the install archive dist/cathode-<version>-linux-amd64.tar.gz
set -euo pipefail
cd "$(dirname "$0")"
MODE="${1:-release}"
IMG="${RUST_IMAGE:-mirror.gcr.io/library/rust:1-alpine}"
mkdir -p .cache/cargo dist
case "$MODE" in
  check)   CMD="cargo check --release" ;;
  dev)     CMD="cargo build && cp target/debug/cathode dist/cathode-dev" ;;
  release) CMD="cargo build --release && cp target/release/cathode dist/cathode" ;;
  *) echo "usage: $0 [check|dev|release]"; exit 1 ;;
esac
docker run --rm --user "$(id -u):$(id -g)" \
  -v "$PWD":/src -v "$PWD/.cache/cargo":/cargo -e CARGO_HOME=/cargo \
  -w /src "$IMG" sh -c "$CMD"

if [ "$MODE" = release ]; then
  VER="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
  PKG="$(mktemp -d)"
  mkdir -p "$PKG/cathode"
  cp dist/cathode install.sh README.md "$PKG/cathode/"
  tar --owner=0 --group=0 --numeric-owner -C "$PKG" -czf "dist/cathode-$VER-linux-amd64.tar.gz" cathode
  rm -rf "$PKG"
  echo "Done: dist/cathode ($(du -h dist/cathode | cut -f1)), dist/cathode-$VER-linux-amd64.tar.gz"
fi
