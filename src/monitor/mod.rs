mod claude;
mod codex;

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

pub(crate) use claude::latest_summary as claude_latest_summary;
pub use claude::snapshot as claude_snapshot;
pub use codex::snapshot as codex_snapshot;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    Claude,
    Codex,
    #[default]
    Unknown,
}

impl AgentKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Unknown => "Agent",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentStatus {
    Working,
    Waiting,
    #[default]
    Stopped,
}

impl AgentStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Working => "Working",
            Self::Waiting => "Waiting for approval",
            Self::Stopped => "Stopped",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AgentSnapshot {
    pub agent: AgentKind,
    pub status: AgentStatus,
    pub summary: String,
    pub model: String,
    pub effort: String,
    pub session_id: String,
    pub project: String,
    pub updated_at: SystemTime,
    pub source: PathBuf,
}

impl AgentSnapshot {
    pub fn empty(agent: AgentKind, summary: impl Into<String>) -> Self {
        Self {
            agent,
            status: AgentStatus::Stopped,
            summary: summary.into(),
            model: "—".to_owned(),
            effort: "—".to_owned(),
            session_id: String::new(),
            project: "No active project".to_owned(),
            updated_at: UNIX_EPOCH,
            source: PathBuf::new(),
        }
    }

    pub fn updated_millis(&self) -> u128 {
        self.updated_at
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentSelection {
    #[default]
    Auto,
    Claude,
    Codex,
}

impl AgentSelection {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Claude, Self::Codex];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto · latest",
            Self::Claude => "Claude",
            Self::Codex => "Codex",
        }
    }
}

impl fmt::Display for AgentSelection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.label())
    }
}

#[derive(Default)]
pub struct Monitor;

impl Monitor {
    pub fn snapshot(&self, selection: AgentSelection) -> AgentSnapshot {
        let codex = crate::bridge::merge_with_bridge(codex_snapshot(), AgentKind::Codex);
        let claude = crate::bridge::merge_with_bridge(claude_snapshot(), AgentKind::Claude);

        match selection {
            AgentSelection::Codex => codex,
            AgentSelection::Claude => claude,
            AgentSelection::Auto => {
                if claude.updated_millis() > codex.updated_millis() {
                    claude
                } else {
                    codex
                }
            }
        }
    }
}

pub(crate) fn latest_jsonl(root: &Path, skip_subagents: bool) -> Option<PathBuf> {
    if !root.exists() {
        return None;
    }

    WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .filter(|entry| {
            !skip_subagents
                || !entry
                    .path()
                    .components()
                    .any(|component| component.as_os_str() == "subagents")
        })
        .filter_map(|entry| {
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, entry.into_path()))
        })
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path)
}

pub(crate) fn modified_time(path: &Path) -> SystemTime {
    path.metadata()
        .and_then(|metadata| metadata.modified())
        .unwrap_or(UNIX_EPOCH)
}

pub(crate) fn project_name(path: &str) -> String {
    path.replace('\\', "/")
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("Unknown project")
        .to_owned()
}

pub(crate) fn clean_summary(input: &str) -> String {
    let collapsed = input
        .replace(['\n', '\r', '\t'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let trimmed = collapsed
        .trim_matches(|character: char| {
            matches!(
                character,
                '#' | '*' | '_' | '`' | '>' | '-' | '[' | ']' | '(' | ')'
            )
        })
        .trim();

    const LIMIT: usize = 520;
    if trimmed.chars().count() <= LIMIT {
        return trimmed.to_owned();
    }

    let shortened = trimmed.chars().take(LIMIT - 1).collect::<String>();
    format!("{shortened}…")
}

pub(crate) fn age_label(time: SystemTime) -> String {
    if time == UNIX_EPOCH {
        return "not connected".to_owned();
    }
    let elapsed = SystemTime::now()
        .duration_since(time)
        .unwrap_or(Duration::ZERO);
    match elapsed.as_secs() {
        0..=4 => "just now".to_owned(),
        5..=59 => format!("{}s ago", elapsed.as_secs()),
        60..=3599 => format!("{}m ago", elapsed.as_secs() / 60),
        3600..=86_399 => format!("{}h ago", elapsed.as_secs() / 3600),
        seconds => format!("{}d ago", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_is_single_line_and_bounded() {
        let summary = clean_summary(&format!("# Hello\n{}", "x".repeat(700)));
        assert!(!summary.contains('\n'));
        assert_eq!(summary.chars().count(), 520);
        assert!(summary.ends_with('…'));
    }

    #[test]
    fn project_name_handles_unix_and_windows_paths() {
        assert_eq!(project_name("/Users/dev/project"), "project");
        assert_eq!(project_name(r"C:\Users\dev\project"), "project");
    }
}
