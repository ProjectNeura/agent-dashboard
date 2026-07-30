use std::collections::HashSet;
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
    let root = codex_root().join("sessions");
    let Some(path) = latest_jsonl(&root, false) else {
        return AgentSnapshot::empty(
            AgentKind::Codex,
            "No Codex session found. Start a Codex task and the dashboard will pick it up.",
        );
    };

    parse_snapshot(&path).unwrap_or_else(|_| {
        let mut empty = AgentSnapshot::empty(
            AgentKind::Codex,
            "The latest Codex session could not be read.",
        );
        empty.source = path;
        empty
    })
}

fn codex_root() -> PathBuf {
    env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".codex")))
        .unwrap_or_else(|| PathBuf::from(".codex"))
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
    let mut effort = String::new();
    let mut summary = String::new();
    let mut project = String::new();
    let mut session_id = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_owned();
    let mut pending_approvals = HashSet::new();

    for line in contents.lines() {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let record_type = record
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let payload = &record["payload"];
        let payload_type = payload
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();

        match record_type {
            "session_meta" => {
                if let Some(id) = payload
                    .get("session_id")
                    .or_else(|| payload.get("id"))
                    .and_then(Value::as_str)
                {
                    session_id = id.to_owned();
                }
                if let Some(cwd) = payload.get("cwd").and_then(Value::as_str) {
                    project = project_name(cwd);
                }
            }
            "turn_context" => {
                if let Some(value) = payload.get("model").and_then(Value::as_str) {
                    model = value.to_owned();
                }
                if let Some(value) = payload.get("effort").and_then(Value::as_str) {
                    effort = value.to_owned();
                }
                if let Some(cwd) = payload.get("cwd").and_then(Value::as_str) {
                    project = project_name(cwd);
                }
            }
            "event_msg" => match payload_type {
                "task_started" => status = AgentStatus::Working,
                "task_complete" => {
                    status = AgentStatus::Stopped;
                    pending_approvals.clear();
                    if let Some(message) = payload.get("last_agent_message").and_then(Value::as_str)
                    {
                        let candidate = clean_summary(message);
                        if !candidate.is_empty() {
                            summary = candidate;
                        }
                    }
                }
                "turn_aborted" => {
                    status = AgentStatus::Stopped;
                    pending_approvals.clear();
                    summary = "The current task was stopped before completion.".to_owned();
                }
                "agent_message" => {
                    if let Some(message) = payload.get("message").and_then(Value::as_str) {
                        let candidate = clean_summary(message);
                        if !candidate.is_empty() {
                            summary = candidate;
                        }
                    }
                }
                _ => {}
            },
            "response_item" => match payload_type {
                "function_call" => {
                    let name = payload
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let arguments = payload
                        .get("arguments")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if call_needs_approval(name, arguments)
                        && let Some(call_id) = payload.get("call_id").and_then(Value::as_str)
                    {
                        pending_approvals.insert(call_id.to_owned());
                    }
                }
                "function_call_output" => {
                    if let Some(call_id) = payload.get("call_id").and_then(Value::as_str) {
                        pending_approvals.remove(call_id);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    if !pending_approvals.is_empty() && status == AgentStatus::Working {
        status = AgentStatus::Waiting;
        summary = "Codex needs approval before it can continue.".to_owned();
    }

    if summary.is_empty() {
        summary = match status {
            AgentStatus::Working => "Codex is working on the current task.".to_owned(),
            AgentStatus::Waiting => "Codex needs approval before it can continue.".to_owned(),
            AgentStatus::Stopped => "No Codex task is currently running.".to_owned(),
        };
    }

    Ok(AgentSnapshot {
        agent: AgentKind::Codex,
        status,
        summary,
        model: fallback(model),
        effort: fallback(effort),
        session_id,
        project: if project.is_empty() {
            "Codex session".to_owned()
        } else {
            project
        },
        updated_at: modified_time(path),
        source: path.to_owned(),
    })
}

fn call_needs_approval(name: &str, arguments: &str) -> bool {
    if name == "request_user_input" {
        return true;
    }

    let Ok(arguments) = serde_json::from_str::<Value>(arguments) else {
        return false;
    };

    arguments
        .get("sandbox_permissions")
        .and_then(Value::as_str)
        .is_some_and(|permission| permission == "require_escalated")
}

fn fallback(value: String) -> String {
    if value.is_empty() {
        "—".to_owned()
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_escalated_calls() {
        assert!(call_needs_approval(
            "exec_command",
            r#"{"cmd":"brew install rust","sandbox_permissions":"require_escalated"}"#
        ));
        assert!(call_needs_approval("request_user_input", "{}"));
        assert!(!call_needs_approval(
            "exec_command",
            r#"{"cmd":"cargo test"}"#
        ));
    }
}
