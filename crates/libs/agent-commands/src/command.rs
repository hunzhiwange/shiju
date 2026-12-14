use agent_bus as bus;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

pub mod event {
    use agent_bus as bus;

    pub const EXECUTED: bus::Definition = bus::Definition { r#type: "command.executed" };
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutedEvent {
    pub name: String,

    #[serde(rename = "sessionID")]
    pub session_id: String,

    pub arguments: String,

    #[serde(rename = "messageID")]
    pub message_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Command,
    Mcp,
    Skill,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub name: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,

    pub template: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtask: Option<bool>,

    pub hints: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub commands: HashMap<String, Info>,
}

pub mod r#default {
    pub const INIT: &str = "init";

    pub const REVIEW: &str = "review";
}

static PROMPT_INITIALIZE: &str = include_str!("template/initialize.txt");

static PROMPT_REVIEW: &str = include_str!("template/review.txt");

pub fn hints(template: &str) -> Vec<String> {
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$\d+").unwrap());

    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for m in RE.find_iter(template) {
        let s = m.as_str().to_string();
        if seen.insert(s.clone()) {
            out.push(s);
        }
    }

    out.sort();

    if template.contains("$ARGUMENTS") {
        out.push("$ARGUMENTS".to_string());
    }

    out
}

pub struct SkillCommand {
    pub name: String,
    pub description: String,
    pub content: String,
}

pub fn load_state(worktree: &str, skills: impl IntoIterator<Item = SkillCommand>) -> State {
    let mut commands: HashMap<String, Info> = HashMap::new();

    commands.insert(
        r#default::INIT.to_string(),
        Info {
            name: r#default::INIT.to_string(),
            description: Some("Create/update AGENTS.md".to_string()),
            agent: None,
            model: None,
            source: Some(Source::Command),
            template: PROMPT_INITIALIZE.replace("${path}", worktree),
            subtask: None,
            hints: hints(PROMPT_INITIALIZE),
        },
    );

    commands.insert(
        r#default::REVIEW.to_string(),
        Info {
            name: r#default::REVIEW.to_string(),
            description: Some(
                "Review changes [commit|branch|pr], defaults to uncommitted".to_string(),
            ),
            agent: None,
            model: None,
            source: Some(Source::Command),
            template: PROMPT_REVIEW.replace("${path}", worktree),
            subtask: Some(true),
            hints: hints(PROMPT_REVIEW),
        },
    );

    for s in skills {
        if commands.contains_key(&s.name) {
            continue;
        }

        commands.insert(
            s.name.clone(),
            Info {
                name: s.name,
                description: Some(s.description),
                agent: None,
                model: None,
                source: Some(Source::Skill),
                template: s.content,
                subtask: None,
                hints: Vec::new(),
            },
        );
    }

    State { commands }
}

pub fn publish_executed(evt: ExecutedEvent, directory: String) -> Result<(), serde_json::Error> {
    bus::publish(event::EXECUTED, evt, Some(directory))
}
