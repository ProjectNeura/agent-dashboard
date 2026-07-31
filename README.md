# Agent Dashboard

A native, full-screen second-screen dashboard for Claude Code and Codex. It
shows the latest active agent, a three-light status signal, the current progress
summary, model, and reasoning effort.

![Agent Dashboard preview](docs/dashboard-preview.png)

![Rust](https://img.shields.io/badge/Rust-native-CE422B)
![Platforms](https://img.shields.io/badge/platform-macOS%20%7C%20Windows-6C8EFF)

## What it monitors

| Agent | Works immediately | Approval detection | Model and effort |
| --- | --- | --- | --- |
| Codex | Yes; reads the latest local session JSONL | Inferred from pending approval/input calls | Read from the live turn context |
| Claude Code | Yes; reads the latest local transcript | Exact with the optional hooks | Exact with the optional status-line bridge; transcript/settings fallback otherwise |

All data stays on the machine. The dashboard makes no network requests.

## Install

The installers download a prebuilt release, verify its SHA-256 checksum, and
install it for the current user. Rust is not required.

### Windows

Open PowerShell and run:

```powershell
irm https://raw.githubusercontent.com/ProjectNeura/agent-dashboard/main/install.ps1 | iex
```

Launch **Agent Dashboard** from the Start Menu. The app and bridge are installed
under `%LOCALAPPDATA%\Agent Dashboard`.

### macOS

Open Terminal and run:

```sh
curl -fsSL https://raw.githubusercontent.com/ProjectNeura/agent-dashboard/main/install.sh | sh
```

Launch **Agent Dashboard** from Finder or Spotlight. The app is installed in
`~/Applications` and the bridge helper in `~/.local/bin`.

Prebuilt archives for Windows, Intel Mac, and Apple silicon Mac are also
available on the [Releases](https://github.com/ProjectNeura/agent-dashboard/releases)
page.

### Optional Claude integration

Codex works immediately. To enable exact Claude approval, model, and effort
monitoring, run:

```powershell
# Windows
& "$env:LOCALAPPDATA\Agent Dashboard\agent-dashboard-bridge.exe" setup-claude
```

```sh
# macOS
~/.local/bin/agent-dashboard-bridge setup-claude
```

The setup command preserves existing hooks, makes a one-time
`settings.json.agent-dashboard.bak`, and does not replace an existing custom
Claude status line.

## Put it on the second display

The dashboard opens full-screen on display 2 by default. The `Move display`
button cycles through connected screens. Press `F11` (or `Esc`) to leave
full-screen. You can also choose a display explicitly or launch it windowed:

```sh
agent-dashboard --screen 2
agent-dashboard --windowed --screen 1
```

The external screen must be set to **Extended Display**, not mirror mode. When
macOS or Windows exposes only one independent desktop, the dashboard disables
`Move display` and shows an orange setup warning along the bottom.

The menu in the top-right switches between `Auto · latest`, `Claude`, and
`Codex`. `Auto` follows whichever agent session was updated most recently.

## Status meanings

- Green — the selected agent has an active turn.
- Orange — the agent is waiting for an approval or explicit user input.
- Red — the turn finished, was stopped, or no session was found.

The dashboard refreshes every 650 ms. It only reads the latest 3 MB of the
newest session file, so old or very long conversations do not make refreshes
progressively slower.

## Run from source

Install the [Rust toolchain](https://rustup.rs/), clone this repository, and
use the source installer for your platform:

```powershell
# Windows
powershell -ExecutionPolicy Bypass -File .\scripts\install-windows.ps1
```

```sh
# macOS
./scripts/install-macos.sh
```

To build and run without installing:

```sh
cargo build --release --locked
./target/release/agent-dashboard
```

To create a portable macOS app bundle inside the repository:

```sh
./scripts/package-macos.sh
```

Useful launch options:

```text
--windowed
--screen 1|2|…
--agent auto|claude|codex
--demo working|waiting|stopped
--size 1920x480
--screenshot /path/to/render.png
```

For a visual test:

```sh
./target/release/agent-dashboard --windowed --demo waiting
```

## Generic bridge

If an agent version moves or changes its local logs, any process can publish a
dashboard record without changing the UI:

```sh
printf '%s' '{
  "agent": "claude",
  "session_id": "build-42",
  "status": "working",
  "summary": "Running the release test suite",
  "model": "claude-opus-4-7",
  "effort": "xhigh",
  "project": "agent-dashboard"
}' | agent-dashboard-bridge ingest
```

Valid statuses are `working`, `waiting`, and `stopped`.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

The UI uses [`eframe`](https://docs.rs/eframe/latest/eframe/) and `egui`. The
two release binaries are:

- `agent-dashboard` — native dashboard application.
- `agent-dashboard-bridge` — console helper used by Claude hooks and generic
  integrations.

## Releasing

Set the version in `Cargo.toml`, update `Cargo.lock`, and push a matching tag:

```sh
git tag v0.1.0
git push origin v0.1.0
```

The release workflow tests and builds Windows x64, Intel Mac, and Apple silicon
Mac packages, generates checksums, and publishes them to GitHub Releases.
