#!/usr/bin/env bash
set -euo pipefail

# Packages VPN Pill into a Universal macOS .app bundle (.zip + .dmg)
# Compatible with macOS 12 Monterey through macOS 26 Tahoe (Apple Silicon + Intel)

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_NAME="VPN Pill"
BIN_NAME="vpn-pill"
DIST_DIR="${ROOT_DIR}/dist"
APP_BUNDLE="${DIST_DIR}/${APP_NAME}.app"
CONTENTS_DIR="${APP_BUNDLE}/Contents"
MACOS_DIR="${CONTENTS_DIR}/MacOS"
RESOURCES_DIR="${CONTENTS_DIR}/Resources"

ARM_BIN="${ROOT_DIR}/target/aarch64-apple-darwin/release/${BIN_NAME}"
X64_BIN="${ROOT_DIR}/target/x86_64-apple-darwin/release/${BIN_NAME}"
UNIVERSAL_BIN="${MACOS_DIR}/${BIN_NAME}"

SKIP_BUILD=false
if [[ "${1:-}" == "--from-targets" ]]; then
    SKIP_BUILD=true
fi

export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-12.0}"

if [[ "${SKIP_BUILD}" == "false" ]]; then
    echo "==> Ensuring Rust macOS targets are installed..."
    rustup target add aarch64-apple-darwin x86_64-apple-darwin

    echo "==> Building for Apple Silicon (aarch64-apple-darwin)..."
    cargo build --release --target aarch64-apple-darwin --manifest-path "${ROOT_DIR}/Cargo.toml"

    echo "==> Building for Intel (x86_64-apple-darwin)..."
    cargo build --release --target x86_64-apple-darwin --manifest-path "${ROOT_DIR}/Cargo.toml"
fi

if [[ ! -f "${ARM_BIN}" || ! -f "${X64_BIN}" ]]; then
    echo "Error: Release binaries not found."
    echo "Expected:"
    echo "  ${ARM_BIN}"
    echo "  ${X64_BIN}"
    exit 1
fi

echo "==> Creating ${APP_NAME}.app bundle..."
rm -rf "${APP_BUNDLE}" "${DIST_DIR}/VPN-Pill-macos-universal.zip" "${DIST_DIR}/VPN-Pill-macos-universal.dmg"
mkdir -p "${MACOS_DIR}" "${RESOURCES_DIR}"

echo "==> Combining architectures with lipo..."
lipo -create "${ARM_BIN}" "${X64_BIN}" -output "${UNIVERSAL_BIN}"
chmod +x "${UNIVERSAL_BIN}"

echo "==> Copying Info.plist..."
cp "${ROOT_DIR}/macos/Info.plist" "${CONTENTS_DIR}/Info.plist"

echo "==> Verifying universal binary..."
lipo -info "${UNIVERSAL_BIN}"

echo "==> Applying ad-hoc code signature (required on Apple Silicon)..."
codesign --force --deep --sign - "${APP_BUNDLE}"

echo "==> Packaging .zip archive..."
ditto -c -k --sequesterRsrc --keepParent "${APP_BUNDLE}" "${DIST_DIR}/VPN-Pill-macos-universal.zip"

echo "==> Packaging .dmg disk image..."
DMG_STAGING="$(mktemp -d)"
cp -R "${APP_BUNDLE}" "${DMG_STAGING}/"
ln -s /Applications "${DMG_STAGING}/Applications"
hdiutil create \
    -volname "${APP_NAME}" \
    -srcfolder "${DMG_STAGING}" \
    -ov \
    -format UDZO \
    "${DIST_DIR}/VPN-Pill-macos-universal.dmg"
rm -rf "${DMG_STAGING}"

echo "==> Done! Artifacts created in ${DIST_DIR}:"
ls -lh "${DIST_DIR}"
