#!/bin/sh
set -eu

REPOSITORY="ProjectNeura/agent-dashboard"
VERSION="${AGENT_DASHBOARD_VERSION:-latest}"
APP_ROOT="${AGENT_DASHBOARD_INSTALL_DIR:-${HOME}/Applications/Agent Dashboard.app}"
BRIDGE_DIR="${AGENT_DASHBOARD_BRIDGE_DIR:-${HOME}/.local/bin}"
OFFLINE_ARCHIVE="${AGENT_DASHBOARD_ARCHIVE:-}"

case "$(uname -m)" in
    arm64|aarch64)
        RELEASE_ARCH="arm64"
        ;;
    x86_64|amd64)
        RELEASE_ARCH="x86_64"
        ;;
    *)
        printf '%s\n' "Unsupported Mac architecture: $(uname -m)" >&2
        exit 1
        ;;
esac

ASSET_NAME="agent-dashboard-macos-${RELEASE_ARCH}.zip"
TEMP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/agent-dashboard-install.XXXXXX")
ARCHIVE="${TEMP_DIR}/${ASSET_NAME}"
CHECKSUM="${ARCHIVE}.sha256"

cleanup() {
    rm -rf "$TEMP_DIR"
}
trap cleanup EXIT HUP INT TERM

if [ -n "$OFFLINE_ARCHIVE" ]; then
    cp "$OFFLINE_ARCHIVE" "$ARCHIVE"
    if [ -f "${OFFLINE_ARCHIVE}.sha256" ]; then
        cp "${OFFLINE_ARCHIVE}.sha256" "$CHECKSUM"
    else
        printf '%s\n' "Warning: no checksum file found next to the offline archive." >&2
    fi
else
    if [ "$VERSION" = "latest" ]; then
        RELEASE_PATH="latest/download"
    else
        RELEASE_PATH="download/${VERSION}"
    fi

    ASSET_URL="https://github.com/${REPOSITORY}/releases/${RELEASE_PATH}/${ASSET_NAME}"
    printf '%s\n' "Downloading Agent Dashboard ${VERSION}..."
    if ! curl --fail --location --silent --show-error "$ASSET_URL" --output "$ARCHIVE" ||
       ! curl --fail --location --silent --show-error "${ASSET_URL}.sha256" --output "$CHECKSUM"; then
        printf '%s\n' \
            "Could not download ${ASSET_NAME}. Make sure the requested GitHub release exists." >&2
        exit 1
    fi
fi

if [ -f "$CHECKSUM" ]; then
    (
        cd "$TEMP_DIR"
        shasum --algorithm 256 --check "$(basename "$CHECKSUM")"
    )
fi

ditto -x -k "$ARCHIVE" "$TEMP_DIR/package"
SOURCE_APP="${TEMP_DIR}/package/Agent Dashboard.app"
if [ ! -x "${SOURCE_APP}/Contents/MacOS/agent-dashboard" ] ||
   [ ! -x "${SOURCE_APP}/Contents/MacOS/agent-dashboard-bridge" ]; then
    printf '%s\n' "The release archive does not contain a complete Agent Dashboard app." >&2
    exit 1
fi

if [ "$APP_ROOT" = "/" ] || [ "$APP_ROOT" = "$HOME" ] || [ -z "$APP_ROOT" ]; then
    printf '%s\n' "Refusing unsafe installation path: ${APP_ROOT}" >&2
    exit 1
fi

mkdir -p "$(dirname "$APP_ROOT")" "$BRIDGE_DIR"
rm -rf "$APP_ROOT"
ditto "$SOURCE_APP" "$APP_ROOT"
install -m 755 \
    "${APP_ROOT}/Contents/MacOS/agent-dashboard-bridge" \
    "${BRIDGE_DIR}/agent-dashboard-bridge"

if [ "${AGENT_DASHBOARD_SETUP_CLAUDE:-0}" = "1" ]; then
    "${BRIDGE_DIR}/agent-dashboard-bridge" setup-claude
fi

printf '\n%s\n' "Agent Dashboard is installed."
printf '%s\n' "  App: ${APP_ROOT}"
printf '%s\n' "  Claude bridge: ${BRIDGE_DIR}/agent-dashboard-bridge"
if [ "${AGENT_DASHBOARD_SETUP_CLAUDE:-0}" != "1" ]; then
    printf '%s\n' "  Optional Claude setup:"
    printf '%s\n' "    ${BRIDGE_DIR}/agent-dashboard-bridge setup-claude"
fi
