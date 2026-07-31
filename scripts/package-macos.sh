#!/bin/sh
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PROJECT_DIR=$(dirname -- "$SCRIPT_DIR")
VERSION=$(sed -n 's/^version = "\([^"]*\)"/\1/p' "${PROJECT_DIR}/Cargo.toml" | head -n 1)
APP_ROOT="${PROJECT_DIR}/dist/Agent Dashboard.app"
CONTENTS_DIR="${APP_ROOT}/Contents"
MACOS_DIR="${CONTENTS_DIR}/MacOS"

cd "$PROJECT_DIR"
cargo build --release --locked

mkdir -p "$MACOS_DIR"
install -m 755 target/release/agent-dashboard "${MACOS_DIR}/agent-dashboard"
install -m 755 target/release/agent-dashboard-bridge "${MACOS_DIR}/agent-dashboard-bridge"
install -m 644 packaging/macos/Info.plist "${CONTENTS_DIR}/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString ${VERSION}" "${CONTENTS_DIR}/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion ${VERSION}" "${CONTENTS_DIR}/Info.plist"

if command -v codesign >/dev/null 2>&1; then
    codesign --force --deep --sign - "$APP_ROOT"
fi

printf '%s\n' "Packaged: ${APP_ROOT}"
