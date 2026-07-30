use std::env;
use std::io::{self, Read};
use std::process::ExitCode;

use agent_dashboard::bridge;
use agent_dashboard::monitor::{AgentSelection, Monitor};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("agent-dashboard-bridge: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut arguments = env::args().skip(1);
    let command = arguments.next().unwrap_or_else(|| "help".to_owned());
    let mut input = String::new();

    match command.as_str() {
        "claude-hook" => {
            io::stdin()
                .read_to_string(&mut input)
                .map_err(|error| format!("could not read hook input: {error}"))?;
            bridge::ingest_claude_hook(&input).map_err(|error| error.to_string())
        }
        "claude-statusline" => {
            io::stdin()
                .read_to_string(&mut input)
                .map_err(|error| format!("could not read status-line input: {error}"))?;
            let line =
                bridge::ingest_claude_statusline(&input).map_err(|error| error.to_string())?;
            println!("{line}");
            Ok(())
        }
        "ingest" => {
            io::stdin()
                .read_to_string(&mut input)
                .map_err(|error| format!("could not read status input: {error}"))?;
            bridge::ingest_generic(&input).map_err(|error| error.to_string())
        }
        "setup-claude" => {
            let report = bridge::install_claude_integration().map_err(|error| error.to_string())?;
            println!("{report}");
            Ok(())
        }
        "paths" => {
            println!("{}", bridge::status_directory().display());
            Ok(())
        }
        "snapshot" => {
            let selection = match arguments.next().as_deref().unwrap_or("auto") {
                "auto" => AgentSelection::Auto,
                "claude" => AgentSelection::Claude,
                "codex" => AgentSelection::Codex,
                value => {
                    return Err(format!(
                        "unknown agent `{value}`; use auto, claude, or codex"
                    ));
                }
            };
            let snapshot = Monitor.snapshot(selection);
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "agent": snapshot.agent,
                    "status": snapshot.status,
                    "summary": snapshot.summary,
                    "model": snapshot.model,
                    "effort": snapshot.effort,
                    "session_id": snapshot.session_id,
                    "project": snapshot.project,
                    "source": snapshot.source
                }))
                .map_err(|error| error.to_string())?
            );
            Ok(())
        }
        "screens" => {
            let screens = ordered_screens()?;
            for (index, screen) in screens.iter().enumerate() {
                println!(
                    "{}: {} · {}x{} at {},{} · scale {} · primary={} · built-in={}",
                    index + 1,
                    screen.friendly_name,
                    screen.width,
                    screen.height,
                    screen.x,
                    screen.y,
                    screen.scale_factor,
                    screen.is_primary,
                    screen.is_builtin
                );
            }
            Ok(())
        }
        "screen-position" => {
            let number = arguments
                .next()
                .and_then(|value| value.parse::<usize>().ok())
                .filter(|value| *value > 0)
                .unwrap_or(1);
            let screens = ordered_screens()?;
            let screen = screens
                .get(number - 1)
                .ok_or_else(|| format!("display {number} is not available"))?;
            println!("{} {} {}", screen.x, screen.y, screens.len());
            Ok(())
        }
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        other => Err(format!("unknown command `{other}`; run with --help")),
    }
}

fn print_help() {
    println!(
        "\
Agent Dashboard bridge

USAGE
  agent-dashboard-bridge claude-hook       Read a Claude Code hook event from stdin
  agent-dashboard-bridge claude-statusline Read Claude status-line JSON from stdin
  agent-dashboard-bridge ingest            Read a generic dashboard record from stdin
  agent-dashboard-bridge setup-claude      Add the monitoring hooks to Claude settings
  agent-dashboard-bridge snapshot [agent]  Print the current auto/claude/codex state
  agent-dashboard-bridge screens           List display numbers and geometry
  agent-dashboard-bridge screen-position N Print x, y, and count for display N
  agent-dashboard-bridge paths             Print the status record directory

GENERIC RECORD
  {{\"agent\":\"claude\",\"session_id\":\"job-1\",\"status\":\"working\",
    \"summary\":\"Running tests\",\"model\":\"claude-opus-4-7\",\"effort\":\"xhigh\"}}
"
    );
}

fn ordered_screens() -> Result<Vec<display_info::DisplayInfo>, String> {
    let mut screens = display_info::DisplayInfo::all()
        .map_err(|error| format!("could not enumerate displays: {error}"))?;
    screens.sort_by_key(|screen| (!screen.is_primary, !screen.is_builtin, screen.x, screen.y));
    Ok(screens)
}
