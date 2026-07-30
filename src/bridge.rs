use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use walkdir::WalkDir;

use crate::monitor::{AgentKind, AgentSnapshot, AgentStatus, clean_summary, project_name};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct BridgeRecord {
    #[serde(default = "schema_version")]
    pub schema_version: u8,
    pub agent: AgentKind,
    pub session_id: String,
    pub status: AgentStatus,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub effort: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub transcript_path: String,
    #[serde(default)]
    pub updated_at_ms: u64,
}

fn schema_version() -> u8 {
    1
}

pub fn status_directory() -> PathBuf {
    if let Some(directory) = std::env::var_os("AGENT_DASHBOARD_CONFIG_DIR") {
        return PathBuf::from(directory).join("status");
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("agent-dashboard")
        .join("status")
}

pub fn ingest_generic(input: &str) -> Result<(), BridgeError> {
    let mut record: BridgeRecord = serde_json::from_str(input)?;
    if record.session_id.trim().is_empty() {
        return Err(BridgeError::Invalid(
            "`session_id` must not be empty".to_owned(),
        ));
    }
    if record.agent == AgentKind::Unknown {
        return Err(BridgeError::Invalid(
            "`agent` must be `claude` or `codex`".to_owned(),
        ));
    }
    record.updated_at_ms = now_millis();
    write_record(&record)?;
    Ok(())
}

pub fn ingest_claude_hook(input: &str) -> Result<(), BridgeError> {
    let hook: Value = serde_json::from_str(input)?;
    let session_id = required_string(&hook, "session_id")?;
    let event = required_string(&hook, "hook_event_name")?;
    let transcript_path = hook
        .get("transcript_path")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let path = record_path(AgentKind::Claude, &session_id);
    let mut record = read_record(&path).unwrap_or_else(|| BridgeRecord {
        schema_version: schema_version(),
        agent: AgentKind::Claude,
        session_id: session_id.clone(),
        status: AgentStatus::Stopped,
        summary: String::new(),
        model: String::new(),
        effort: String::new(),
        project: String::new(),
        transcript_path: transcript_path.clone(),
        updated_at_ms: now_millis(),
    });

    record.transcript_path = transcript_path;
    if let Some(cwd) = hook.get("cwd").and_then(Value::as_str) {
        record.project = project_name(cwd);
    }
    record.status = match event.as_str() {
        "PermissionRequest" => AgentStatus::Waiting,
        "Stop" | "StopFailure" | "SessionEnd" => AgentStatus::Stopped,
        "SessionStart" | "UserPromptSubmit" | "PreToolUse" | "PostToolUse"
        | "PostToolUseFailure" | "SubagentStart" | "SubagentStop" => AgentStatus::Working,
        _ => record.status,
    };

    record.summary = hook_summary(&hook, &event, &record);
    record.updated_at_ms = now_millis();
    write_record(&record)?;
    Ok(())
}

pub fn ingest_claude_statusline(input: &str) -> Result<String, BridgeError> {
    let status: Value = serde_json::from_str(input)?;
    let session_id = required_string(&status, "session_id")?;
    let path = record_path(AgentKind::Claude, &session_id);
    let transcript_path = status
        .get("transcript_path")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let mut record = read_record(&path).unwrap_or_else(|| BridgeRecord {
        schema_version: schema_version(),
        agent: AgentKind::Claude,
        session_id: session_id.clone(),
        status: AgentStatus::Stopped,
        summary: String::new(),
        model: String::new(),
        effort: String::new(),
        project: String::new(),
        transcript_path: transcript_path.clone(),
        updated_at_ms: now_millis(),
    });

    record.transcript_path = transcript_path;
    record.model = status
        .pointer("/model/id")
        .or_else(|| status.pointer("/model/display_name"))
        .and_then(Value::as_str)
        .unwrap_or("—")
        .to_owned();
    record.effort = status
        .pointer("/effort/level")
        .and_then(Value::as_str)
        .unwrap_or("auto")
        .to_owned();
    if let Some(cwd) = status
        .pointer("/workspace/current_dir")
        .or_else(|| status.get("cwd"))
        .and_then(Value::as_str)
    {
        record.project = project_name(cwd);
    }
    if let Some(summary) = summary_from_transcript(&record.transcript_path) {
        record.summary = summary;
    }
    record.updated_at_ms = now_millis();
    write_record(&record)?;

    Ok(format!(
        "{} · {} · dashboard live",
        display_value(&record.model),
        display_value(&record.effort)
    ))
}

pub fn install_claude_integration() -> Result<String, BridgeError> {
    let claude_root = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".claude")))
        .unwrap_or_else(|| PathBuf::from(".claude"));
    fs::create_dir_all(&claude_root)?;
    let settings_path = claude_root.join("settings.json");
    let mut settings = if settings_path.exists() {
        let contents = fs::read_to_string(&settings_path)?;
        serde_json::from_str::<Value>(&contents)?
    } else {
        Value::Object(serde_json::Map::new())
    };
    if !settings.is_object() {
        return Err(BridgeError::Invalid(format!(
            "{} does not contain a JSON object",
            settings_path.display()
        )));
    }

    let executable = std::env::current_exe()?;
    let executable = executable.to_string_lossy().replace('\\', "\\\\");
    let hook_command = format!("\"{executable}\" claude-hook");
    let statusline_command = format!("\"{executable}\" claude-statusline");
    let events = [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "PostToolUseFailure",
        "PermissionRequest",
        "Stop",
        "StopFailure",
        "SessionEnd",
    ];

    let object = settings.as_object_mut().expect("validated as object");
    let hooks = object
        .entry("hooks")
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    let Some(hooks) = hooks.as_object_mut() else {
        return Err(BridgeError::Invalid(
            "`hooks` in Claude settings is not an object".to_owned(),
        ));
    };

    for event in events {
        let handlers = hooks
            .entry(event)
            .or_insert_with(|| Value::Array(Vec::new()));
        let Some(handlers) = handlers.as_array_mut() else {
            return Err(BridgeError::Invalid(format!(
                "`hooks.{event}` in Claude settings is not an array"
            )));
        };
        let already_installed = handlers.iter().any(|handler| {
            handler
                .pointer("/hooks/0/command")
                .and_then(Value::as_str)
                .is_some_and(|command| command.contains("agent-dashboard-bridge"))
        });
        if !already_installed {
            let mut handler = serde_json::json!({
                "hooks": [{
                    "type": "command",
                    "command": hook_command
                }]
            });
            if matches!(
                event,
                "PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "PermissionRequest"
            ) {
                handler
                    .as_object_mut()
                    .expect("literal object")
                    .insert("matcher".to_owned(), Value::String(".*".to_owned()));
            }
            handlers.push(handler);
        }
    }

    let installed_statusline = if object.contains_key("statusLine") {
        false
    } else {
        object.insert(
            "statusLine".to_owned(),
            serde_json::json!({
                "type": "command",
                "command": statusline_command,
                "refreshInterval": 2
            }),
        );
        true
    };

    if settings_path.exists() {
        let backup = claude_root.join("settings.json.agent-dashboard.bak");
        if !backup.exists() {
            fs::copy(&settings_path, backup)?;
        }
    }
    let temporary = settings_path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temporary, serde_json::to_vec_pretty(&settings)?)?;
    if fs::rename(&temporary, &settings_path).is_err() {
        fs::write(&settings_path, serde_json::to_vec_pretty(&settings)?)?;
        let _ = fs::remove_file(temporary);
    }

    let statusline_note = if installed_statusline {
        "The live model/effort status line was installed too."
    } else {
        "Your existing Claude status line was preserved; model/effort will use transcript and settings fallbacks."
    };
    Ok(format!(
        "Claude monitoring hooks installed in {}. {statusline_note} Restart Claude Code to activate them.",
        settings_path.display()
    ))
}

pub fn merge_with_bridge(mut direct: AgentSnapshot, agent: AgentKind) -> AgentSnapshot {
    let Some(bridge) = latest_bridge(agent) else {
        return direct;
    };

    let bridge_time = UNIX_EPOCH + Duration::from_millis(bridge.updated_at_ms);
    let bridge_is_relevant = bridge_time >= direct.updated_at
        || direct
            .updated_at
            .duration_since(bridge_time)
            .is_ok_and(|delta| delta < Duration::from_secs(5));

    if !bridge_is_relevant {
        return direct;
    }

    direct.status = bridge.status;
    if !bridge.summary.is_empty() {
        direct.summary = bridge.summary;
    }
    if !bridge.model.is_empty() {
        direct.model = bridge.model;
    }
    if !bridge.effort.is_empty() {
        direct.effort = bridge.effort;
    }
    if !bridge.project.is_empty() {
        direct.project = bridge.project;
    }
    direct.session_id = bridge.session_id;
    direct.updated_at = bridge_time;
    direct.source = record_path(agent, &direct.session_id);
    direct
}

fn latest_bridge(agent: AgentKind) -> Option<BridgeRecord> {
    WalkDir::new(status_directory())
        .max_depth(1)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| {
            let record = read_record(entry.path())?;
            (record.agent == agent).then_some(record)
        })
        .max_by_key(|record| record.updated_at_ms)
}

fn hook_summary(hook: &Value, event: &str, record: &BridgeRecord) -> String {
    if event == "PermissionRequest" {
        let tool = hook
            .get("tool_name")
            .and_then(Value::as_str)
            .unwrap_or("an action");
        return format!("Claude is waiting for approval to use {tool}.");
    }
    if let Some(message) = hook
        .get("last_assistant_message")
        .or_else(|| hook.get("prompt"))
        .and_then(Value::as_str)
    {
        let summary = clean_summary(message);
        if !summary.is_empty() {
            return summary;
        }
    }
    if let Some(summary) = summary_from_transcript(&record.transcript_path) {
        return summary;
    }
    match record.status {
        AgentStatus::Working => "Claude is working on the current task.".to_owned(),
        AgentStatus::Waiting => "Claude needs approval before it can continue.".to_owned(),
        AgentStatus::Stopped => "No Claude task is currently running.".to_owned(),
    }
}

fn summary_from_transcript(transcript: &str) -> Option<String> {
    if transcript.is_empty() {
        return None;
    }
    crate::monitor::claude_latest_summary(Path::new(transcript))
}

fn write_record(record: &BridgeRecord) -> Result<(), BridgeError> {
    let directory = status_directory();
    fs::create_dir_all(&directory)?;
    let path = record_path(record.agent, &record.session_id);
    let contents = serde_json::to_vec_pretty(record)?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temporary, &contents)?;

    if fs::rename(&temporary, &path).is_err() {
        fs::write(&path, contents)?;
        let _ = fs::remove_file(temporary);
    }
    Ok(())
}

fn read_record(path: &Path) -> Option<BridgeRecord> {
    let contents = fs::read_to_string(path).ok()?;
    serde_json::from_str(&contents).ok()
}

fn record_path(agent: AgentKind, session_id: &str) -> PathBuf {
    let safe_id = session_id
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    status_directory().join(format!(
        "{}-{safe_id}.json",
        agent.label().to_ascii_lowercase()
    ))
}

fn required_string(value: &Value, key: &str) -> Result<String, BridgeError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| BridgeError::Invalid(format!("missing `{key}`")))
}

fn display_value(value: &str) -> &str {
    if value.is_empty() { "—" } else { value }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

#[derive(Debug)]
pub enum BridgeError {
    Io(io::Error),
    Json(serde_json::Error),
    Invalid(String),
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "{error}"),
            Self::Json(error) => write!(formatter, "{error}"),
            Self::Invalid(error) => formatter.write_str(error),
        }
    }
}

impl From<io::Error> for BridgeError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for BridgeError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_names_are_sanitized() {
        let path = record_path(AgentKind::Claude, "../../unsafe session");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("claude-______unsafe_session.json")
        );
    }
}
