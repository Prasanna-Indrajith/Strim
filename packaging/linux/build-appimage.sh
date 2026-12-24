#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

SKIP_BUILD=0
if [[ "${1:-}" == "--skip-build" ]]; then
  SKIP_BUILD=1
fi

ARCH="${ARCH:-x86_64}"
VERSION="${VERSION:-$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n1)}"
APP_NAME="Strim"
APPDIR="$ROOT_DIR/target/appimage/${APP_NAME}.AppDir"
OUT_DIR="$ROOT_DIR/dist"
OUT_FILE="$OUT_DIR/${APP_NAME}-${VERSION}-${ARCH}.AppImage"

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  echo "==> Building ${APP_NAME} v${VERSION} (release)..."
  cargo build --release --locked
fi

BIN_PATH="$ROOT_DIR/target/release/${APP_NAME}"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Error: Release binary not found at $BIN_PATH" >&2
  exit 1
fi

echo "==> Assembling AppDir at $APPDIR..."
rm -rf "$APPDIR"
mkdir -p \
  "$APPDIR/usr/bin" \
  "$APPDIR/usr/share/applications" \
  "$APPDIR/usr/share/icons/hicolor/512x512/apps" \
  "$APPDIR/usr/share/icons/hicolor/scalable/apps" \
  "$APPDIR/usr/share/metainfo" \
  "$OUT_DIR"

cp "$BIN_PATH" "$APPDIR/usr/bin/${APP_NAME}"
chmod 0755 "$APPDIR/usr/bin/${APP_NAME}"

cp "$ROOT_DIR/packaging/linux/strim.desktop" "$APPDIR/strim.desktop"
cp "$ROOT_DIR/packaging/linux/strim.desktop" "$APPDIR/usr/share/applications/strim.desktop"
cp "$ROOT_DIR/packaging/linux/io.github.strim.metainfo.xml" "$APPDIR/usr/share/metainfo/io.github.strim.metainfo.xml"

cp "$ROOT_DIR/assets/brand/strim-app-icon.png" "$APPDIR/strim.png"
cp "$ROOT_DIR/assets/brand/strim-app-icon.png" "$APPDIR/.DirIcon"
cp "$ROOT_DIR/assets/brand/strim-app-icon.png" "$APPDIR/usr/share/icons/hicolor/512x512/apps/strim.png"
cp "$ROOT_DIR/assets/brand/strim-app-icon.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/strim.svg"

cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/Strim" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

APPIMAGETOOL="$(command -v appimagetool || true)"
if [[ -z "$APPIMAGETOOL" ]]; then
  TOOLS_DIR="$ROOT_DIR/target/appimage/tools"
  mkdir -p "$TOOLS_DIR"
  APPIMAGETOOL="$TOOLS_DIR/appimagetool-${ARCH}.AppImage"
  if [[ ! -x "$APPIMAGETOOL" ]]; then
    echo "==> Downloading appimagetool (${ARCH})..."
    curl -fsSL \
      "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage" \
      -o "$APPIMAGETOOL"
    chmod 0755 "$APPIMAGETOOL"
  fi
fi

echo "==> Packaging $OUT_FILE..."
ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" "$APPDIR" "$OUT_FILE"
chmod 0755 "$OUT_FILE"

(cd "$OUT_DIR" && sha256sum "$(basename "$OUT_FILE")" > "${APP_NAME}-${VERSION}-${ARCH}.AppImage.sha256")
echo "==> Done: $OUT_FILE"
