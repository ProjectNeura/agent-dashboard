use std::env;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{
    AgentKind, AgentSnapshot, AgentStatus, clean_summary, latest_jsonl, modified_time, project_name,
};

const MAX_TAIL_BYTES: u64 = 3 * 1024 * 1024;

pub fn snapshot() -> AgentSnapshot {
    let root = claude_root().join("projects");
    let Some(path) = latest_jsonl(&root, true) else {
        return AgentSnapshot::empty(
            AgentKind::Claude,
            "No Claude Code session found. Start Claude Code or install the optional bridge.",
        );
    };

    parse_snapshot(&path).unwrap_or_else(|_| {
        let mut empty = AgentSnapshot::empty(
            AgentKind::Claude,
            "The latest Claude session could not be read.",
        );
        empty.source = path;
        empty
    })
}

pub(crate) fn latest_summary(path: &Path) -> Option<String> {
    parse_snapshot(path).ok().map(|snapshot| snapshot.summary)
}

fn claude_root() -> PathBuf {
    env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".claude")))
        .unwrap_or_else(|| PathBuf::from(".claude"))
}

fn parse_snapshot(path: &Path) -> Result<AgentSnapshot, std::io::Error> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let start = length.saturating_sub(MAX_TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;

    let mut contents = String::new();
    file.read_to_string(&mut contents)?;
    if start > 0
        && let Some(first_newline) = contents.find('\n')
    {
        contents.drain(..=first_newline);
    }

    let mut status = AgentStatus::Stopped;
    let mut model = String::new();
    let mut summary = String::new();
    let mut project = String::new();
    let mut session_id = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_owned();

    for line in contents.lines() {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(id) = record.get("sessionId").and_then(Value::as_str) {
            session_id = id.to_owned();
        }
        if let Some(cwd) = record.get("cwd").and_then(Value::as_str) {
            project = project_name(cwd);
        }

        match record
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
        {
            "user" => {
                status = AgentStatus::Working;
                if let Some(prompt) = record
                    .pointer("/message/content")
                    .and_then(Value::as_str)
                    .or_else(|| record.get("prompt").and_then(Value::as_str))
                {
                    let candidate = clean_summary(prompt);
                    if !candidate.is_empty() {
                        summary = candidate;
                    }
                }
            }
            "assistant" => {
                if let Some(value) = record.pointer("/message/model").and_then(Value::as_str) {
                    model = value.to_owned();
                }

                let mut has_tool_use = false;
                if let Some(content) = record.pointer("/message/content").and_then(Value::as_array)
                {
                    for item in content {
                        match item.get("type").and_then(Value::as_str).unwrap_or_default() {
                            "text" => {
                                if let Some(text) = item.get("text").and_then(Value::as_str) {
                                    let candidate = clean_summary(text);
                                    if !candidate.is_empty() {
                                        summary = candidate;
                                    }
                                }
                            }
                            "tool_use" => has_tool_use = true,
                            _ => {}
                        }
                    }
                }

                status = if has_tool_use
                    || record
                        .pointer("/message/stop_reason")
                        .and_then(Value::as_str)
                        .is_some_and(|reason| reason == "tool_use")
                {
                    AgentStatus::Working
                } else {
                    AgentStatus::Stopped
                };
            }
            "system" => {
                let subtype = record
                    .get("subtype")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if matches!(subtype, "stop" | "turn_duration" | "session_end") {
                    status = AgentStatus::Stopped;
                }
            }
            _ => {}
        }
    }

    if summary.is_empty() {
        summary = match status {
            AgentStatus::Working => "Claude is working on the current task.".to_owned(),
            AgentStatus::Waiting => "Claude needs approval before it can continue.".to_owned(),
            AgentStatus::Stopped => "No Claude task is currently running.".to_owned(),
        };
    }

    let effort = env::var("CLAUDE_CODE_EFFORT_LEVEL")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(configured_effort)
        .unwrap_or_else(|| "auto".to_owned());

    Ok(AgentSnapshot {
        agent: AgentKind::Claude,
        status,
        summary,
        model: if model.is_empty() {
            "—".to_owned()
        } else {
            model
        },
        effort,
        session_id,
        project: if project.is_empty() {
            "Claude session".to_owned()
        } else {
            project
        },
        updated_at: modified_time(path),
        source: path.to_owned(),
    })
}

fn configured_effort() -> Option<String> {
    let settings = claude_root().join("settings.json");
    let contents = std::fs::read_to_string(settings).ok()?;
    serde_json::from_str::<Value>(&contents)
        .ok()?
        .get("effortLevel")
        .and_then(Value::as_str)
        .map(str::to_owned)
}
