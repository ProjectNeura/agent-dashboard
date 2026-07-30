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

## Install on macOS

Install the Rust toolchain if it is not already available:

```sh
brew install rust
```

Then, from this directory:

```sh
./scripts/install-macos.sh
```

This creates `Agent Dashboard.app` in `~/Applications` and installs the bridge
helper in `~/.local/bin`. Launch it from Finder or Spotlight.

To create a portable app bundle inside the repository instead:

```sh
./scripts/package-macos.sh
```

For exact Claude approval, model, and effort monitoring, run:

```sh
~/.local/bin/agent-dashboard-bridge setup-claude
```

The setup command preserves existing hooks, makes a one-time
`settings.json.agent-dashboard.bak`, and does not replace an existing custom
Claude status line.

## Install on Windows

Install Rust with [rustup](https://rustup.rs/), open PowerShell in this
directory, and run:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\install-windows.ps1
```

The script installs both executables under
`%LOCALAPPDATA%\Agent Dashboard` and creates a Start Menu shortcut. For the
exact Claude integration:

```powershell
& "$env:LOCALAPPDATA\Agent Dashboard\agent-dashboard-bridge.exe" setup-claude
```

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

```sh
cargo build --release
./target/release/agent-dashboard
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
