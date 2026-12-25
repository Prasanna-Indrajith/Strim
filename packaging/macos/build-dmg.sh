#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

TARGET="${1:-aarch64-apple-darwin}"
VERSION="${VERSION:-$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n1)}"
APP_NAME="Strim"

case "$TARGET" in
  aarch64-apple-darwin) ARCH_LABEL="aarch64" ;;
  x86_64-apple-darwin)  ARCH_LABEL="x86_64" ;;
  *)
    echo "Unsupported macOS target: $TARGET" >&2
    exit 1
    ;;
esac

BIN_PATH="$ROOT_DIR/target/${TARGET}/release/${APP_NAME}"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Error: Release binary not found at $BIN_PATH" >&2
  exit 1
fi

STAGE_DIR="$ROOT_DIR/target/macos/${ARCH_LABEL}"
APP_BUNDLE="${STAGE_DIR}/${APP_NAME}.app"
DMG_SRC="${STAGE_DIR}/dmg-root"
OUT_DIR="$ROOT_DIR/dist"
OUT_DMG="${OUT_DIR}/${APP_NAME}-${VERSION}-${ARCH_LABEL}-macos.dmg"

echo "==> Assembling ${APP_NAME}.app (${ARCH_LABEL})..."
rm -rf "$STAGE_DIR"
mkdir -p \
  "${APP_BUNDLE}/Contents/MacOS" \
  "${APP_BUNDLE}/Contents/Resources" \
  "$DMG_SRC" \
  "$OUT_DIR"

cp "$BIN_PATH" "${APP_BUNDLE}/Contents/MacOS/${APP_NAME}"
chmod 0755 "${APP_BUNDLE}/Contents/MacOS/${APP_NAME}"
cp "$ROOT_DIR/assets/brand/strim-app-icon.icns" "${APP_BUNDLE}/Contents/Resources/${APP_NAME}.icns"
sed "s/__VERSION__/${VERSION}/g" "$ROOT_DIR/packaging/macos/Info.plist" > "${APP_BUNDLE}/Contents/Info.plist"

# Ad-hoc sign so Apple Silicon macOS allows launching without a Gatekeeper crash
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$APP_BUNDLE"
fi

cp -R "$APP_BUNDLE" "${DMG_SRC}/${APP_NAME}.app"
ln -s /Applications "${DMG_SRC}/Applications"

echo "==> Creating ${OUT_DMG}..."
rm -f "$OUT_DMG"
hdiutil create \
  -volname "${APP_NAME} ${VERSION}" \
  -srcfolder "$DMG_SRC" \
  -ov \
  -format UDZO \
  "$OUT_DMG"

(cd "$OUT_DIR" && shasum -a 256 "$(basename "$OUT_DMG")" > "$(basename "$OUT_DMG").sha256")
echo "==> Done: ${OUT_DMG}"
