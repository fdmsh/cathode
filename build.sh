#!/usr/bin/env bash
# Builds a static (musl) binary inside Docker — nothing needs to be installed on the host.
# Usage: ./build.sh [check|dev|release]
#   release → dist/pray and the install archive dist/pray-<version>-linux-amd64.tar.gz
set -euo pipefail
cd "$(dirname "$0")"
MODE="${1:-release}"
IMG="${RUST_IMAGE:-mirror.gcr.io/library/rust:1-alpine}"
mkdir -p .cache/cargo dist
case "$MODE" in
  check)   CMD="cargo check --release" ;;
  dev)     CMD="cargo build && cp target/debug/pray dist/pray-dev" ;;
  release) CMD="cargo build --release && cp target/release/pray dist/pray" ;;
  *) echo "usage: $0 [check|dev|release]"; exit 1 ;;
esac
docker run --rm --user "$(id -u):$(id -g)" \
  -v "$PWD":/src -v "$PWD/.cache/cargo":/cargo -e CARGO_HOME=/cargo \
  -w /src "$IMG" sh -c "$CMD"

if [ "$MODE" = release ]; then
  VER="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
  PKG="$(mktemp -d)"
  mkdir -p "$PKG/pray"
  cp dist/pray install.sh README.md "$PKG/pray/"
  tar --owner=0 --group=0 --numeric-owner -C "$PKG" -czf "dist/pray-$VER-linux-amd64.tar.gz" pray
  rm -rf "$PKG"
  echo "Done: dist/pray ($(du -h dist/pray | cut -f1)), dist/pray-$VER-linux-amd64.tar.gz"
fi
