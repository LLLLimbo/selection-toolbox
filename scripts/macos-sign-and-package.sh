#!/usr/bin/env bash
set -euo pipefail

# Signs the built macOS .app bundle (sidecar + main bundle), verifies the signature strictly,
# and packages a clean DMG when using ad-hoc signing (i.e. when APPLE_CERTIFICATE is not set).
# When official Developer ID signing/notarization secrets are configured, Tauri signs and
# packages the DMG directly and this script validates the resulting bundle and DMG.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_PATH="${1:-$ROOT_DIR/target/release/bundle/macos/OzonSelection.app}"
DMG_DIR="${2:-$ROOT_DIR/target/release/bundle/dmg}"
SIGN_MODE="${3:-adhoc}" # "adhoc" or "verify-only"

if [[ ! -d "$APP_PATH" ]]; then
  echo "::error::macOS app bundle not found at $APP_PATH"
  exit 1
fi

VERSION="$(node -e "const c = JSON.parse(require('fs').readFileSync(process.argv[1], 'utf8')); process.stdout.write(c.version || '0.1.0');" "$ROOT_DIR/src-tauri/tauri.conf.json")"
HOST_ARCH="$(uname -m)"
if [[ "$HOST_ARCH" == "arm64" ]]; then
  DMG_ARCH="aarch64"
else
  DMG_ARCH="$HOST_ARCH"
fi

echo "==> Inspecting macOS bundle: $APP_PATH (version=$VERSION, arch=$DMG_ARCH, mode=$SIGN_MODE)"

SIDECAR_PATH="$APP_PATH/Contents/MacOS/ozon-sel-mcp"
if [[ ! -f "$SIDECAR_PATH" ]]; then
  echo "::error::Bundled MCP sidecar missing at $SIDECAR_PATH"
  exit 1
fi

if [[ "$SIGN_MODE" == "adhoc" ]]; then
  echo "==> Stripping extended attributes from $APP_PATH"
  xattr -cr "$APP_PATH"

  echo "==> Ensuring executable permissions on binaries inside Contents/MacOS"
  chmod +x "$APP_PATH"/Contents/MacOS/*

  echo "==> Applying inside-out ad-hoc code signature (sidecar -> bundle)"
  codesign --force --sign - "$SIDECAR_PATH"
  codesign --force --deep --sign - "$APP_PATH"
fi

echo "==> Verifying strict code signature on sidecar and .app bundle"
codesign --verify --strict --verbose=2 "$SIDECAR_PATH"
codesign --verify --deep --strict --verbose=2 "$APP_PATH"
codesign -dv --verbose=4 "$APP_PATH" 2>&1 || true

if [[ "$SIGN_MODE" == "verify-only" ]]; then
  echo "==> Verifying notarization/Gatekeeper assessment (informational if not notarized)"
  spctl -a -vvv -t exec "$APP_PATH" || true
  exit 0
fi

mkdir -p "$DMG_DIR"
DMG_PATH="$DMG_DIR/OzonSelection_${VERSION}_${DMG_ARCH}.dmg"
rm -f "$DMG_PATH"

TMP_BASE="${TMPDIR:-/tmp}"
TMP_BASE="${TMP_BASE%/}"
STAGE_DIR="$(mktemp -d "$TMP_BASE/ozon-dmg-stage.XXXXXX")"
VERIFY_MOUNT="$(mktemp -d "$TMP_BASE/ozon-dmg-verify.XXXXXX")"
DMG_ATTACHED=0

detach_verify_mount() {
  if [[ "$DMG_ATTACHED" -eq 1 ]]; then
    hdiutil detach "$VERIFY_MOUNT" -quiet || hdiutil detach "$VERIFY_MOUNT" -force -quiet || true
    DMG_ATTACHED=0
  fi
}

cleanup() {
  detach_verify_mount
  rm -rf "$STAGE_DIR" "$VERIFY_MOUNT"
}
trap cleanup EXIT

echo "==> Staging signed OzonSelection.app into DMG directory"
ditto "$APP_PATH" "$STAGE_DIR/OzonSelection.app"
ln -s /Applications "$STAGE_DIR/Applications"

cat <<'EOF' > "$STAGE_DIR/首次打开说明.txt"
Ozon 智能选品 (OzonSelection) — macOS 安装与首次打开说明
========================================================

1. 请先将 OzonSelection.app 拖入右侧的 Applications（应用程序）文件夹中。
   （请不要直接在 DMG 镜像内双击运行。）

2. 如果这是未经过 Apple 公证（Notarization）的内部测试版，且安装包通过微信 / 浏览器下载，
   macOS Gatekeeper 会给文件附加隔离标记（com.apple.quarantine），首次双击时可能提示：
   “OzonSelection” 已损坏，无法打开。你应该将它移到废纸篓。

   这并不是安装包损坏，只需打开「终端 (Terminal)」执行以下一行命令移除隔离标记即可（仅首次需要）：

   xattr -cr /Applications/OzonSelection.app && open /Applications/OzonSelection.app

3. 后续直接从“应用程序”或启动台正常打开即可。
   （当仓库配置 Apple Developer ID 证书与公证密钥后，CI 将自动产出官方公证版本，无需此步骤。）
EOF

echo "==> Building compressed DMG: $DMG_PATH"
created=0
for attempt in 1 2 3; do
  if hdiutil create \
    -volname "OzonSelection" \
    -srcfolder "$STAGE_DIR" \
    -ov \
    -format UDZO \
    -imagekey zlib-level=9 \
    "$DMG_PATH"; then
    created=1
    break
  fi
  echo "hdiutil create attempt $attempt failed (likely transient resource busy); retrying in 3s..."
  sleep 3
done

if [[ "$created" -ne 1 ]]; then
  echo "::error::Failed to create macOS DMG after 3 attempts"
  exit 1
fi

echo "==> Mounting DMG to verify packaged bundle signature and contents"
hdiutil attach -nobrowse -readonly -mountpoint "$VERIFY_MOUNT" "$DMG_PATH"
DMG_ATTACHED=1
test -L "$VERIFY_MOUNT/Applications"
test -x "$VERIFY_MOUNT/OzonSelection.app/Contents/MacOS/ozon-sel-mcp"
codesign --verify --deep --strict --verbose=2 "$VERIFY_MOUNT/OzonSelection.app"
detach_verify_mount
echo "==> macOS DMG verification passed: $DMG_PATH"
