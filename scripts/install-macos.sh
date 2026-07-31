#!/bin/sh
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PROJECT_DIR=$(dirname -- "$SCRIPT_DIR")
VERSION=$(sed -n 's/^version = "\([^"]*\)"/\1/p' "${PROJECT_DIR}/Cargo.toml" | head -n 1)
APP_ROOT="${HOME}/Applications/Agent Dashboard.app"
CONTENTS_DIR="${APP_ROOT}/Contents"
MACOS_DIR="${CONTENTS_DIR}/MacOS"
BRIDGE_DIR="${HOME}/.local/bin"

if ! command -v cargo >/dev/null 2>&1; then
    printf '%s\n' "Rust is required for a source install." >&2
    printf '%s\n' "Install it from https://rustup.rs/ and run this script again." >&2
    exit 1
fi

cd "$PROJECT_DIR"
cargo build --release --locked

mkdir -p "$MACOS_DIR" "$BRIDGE_DIR"
install -m 755 target/release/agent-dashboard "${MACOS_DIR}/agent-dashboard"
install -m 755 target/release/agent-dashboard-bridge "${MACOS_DIR}/agent-dashboard-bridge"
install -m 755 target/release/agent-dashboard-bridge "${BRIDGE_DIR}/agent-dashboard-bridge"
install -m 644 packaging/macos/Info.plist "${CONTENTS_DIR}/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString ${VERSION}" "${CONTENTS_DIR}/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion ${VERSION}" "${CONTENTS_DIR}/Info.plist"

if command -v codesign >/dev/null 2>&1; then
    codesign --force --deep --sign - "$APP_ROOT"
fi

printf '%s\n' "Installed: ${APP_ROOT}"
printf '%s\n' "Claude bridge: ${BRIDGE_DIR}/agent-dashboard-bridge"
printf '%s\n' "Optional Claude setup:"
printf '%s\n' "  ${BRIDGE_DIR}/agent-dashboard-bridge setup-claude"
