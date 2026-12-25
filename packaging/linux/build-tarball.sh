#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

SKIP_BUILD=0
if [[ "${1:-}" == "--skip-build" ]]; then
  SKIP_BUILD=1
fi

ARCH="${ARCH:-$(uname -m)}"
VERSION="${VERSION:-$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n1)}"
APP_NAME="Strim"
STAGE_NAME="${APP_NAME}-${VERSION}-${ARCH}-linux"
STAGE_DIR="$ROOT_DIR/target/tarball/${STAGE_NAME}"
OUT_DIR="$ROOT_DIR/dist"
OUT_FILE="$OUT_DIR/${STAGE_NAME}.tar.gz"

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  echo "==> Building ${APP_NAME} v${VERSION} (${ARCH}, release)..."
  cargo build --release --locked
fi

BIN_PATH="$ROOT_DIR/target/release/${APP_NAME}"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Error: Release binary not found at $BIN_PATH" >&2
  exit 1
fi

echo "==> Staging portable tarball at $STAGE_DIR..."
rm -rf "$STAGE_DIR"
mkdir -p "$STAGE_DIR" "$OUT_DIR"

cp "$BIN_PATH" "$STAGE_DIR/${APP_NAME}"
chmod 0755 "$STAGE_DIR/${APP_NAME}"
cp "$ROOT_DIR/README.md" "$STAGE_DIR/README.md"
cp "$ROOT_DIR/packaging/linux/strim.desktop" "$STAGE_DIR/strim.desktop"
cp "$ROOT_DIR/assets/brand/strim-app-icon.png" "$STAGE_DIR/strim.png"
cp "$ROOT_DIR/assets/brand/strim-app-icon.svg" "$STAGE_DIR/strim.svg"

echo "==> Creating $OUT_FILE..."
tar -C "$(dirname "$STAGE_DIR")" -czf "$OUT_FILE" "$STAGE_NAME"

(cd "$OUT_DIR" && sha256sum "$(basename "$OUT_FILE")" > "${STAGE_NAME}.tar.gz.sha256")
echo "==> Done: $OUT_FILE"
