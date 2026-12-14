pub use permission_types::{Action, Rule, Ruleset};

use agent_paths as global;
use ordered_id as id;
use permission_engine::wildcard_match;
pub use permission_engine::{disabled, evaluate, merge};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

fn expand(pattern: &str) -> String {
    let home = global::paths().home.to_string_lossy().to_string();

    if pattern == "~" {
        return home;
    }

    if let Some(rest) = pattern.strip_prefix("~/") {
        return format!("{home}/{rest}");
    }

    if pattern == "$HOME" {
        return home;
    }

    if let Some(rest) = pattern.strip_prefix("$HOME/") {
        return format!("{home}/{rest}");
    }

    pattern.to_string()
}

pub fn from_config(permission: &Value) -> Ruleset {
    permission_engine::from_config(permission, expand)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolInfo {
    pub message_id: String,
    pub call_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub id: String,
    pub session_id: String,
    pub permission: String,
    pub patterns: Vec<String>,
    pub metadata: Map<String, Value>,
    pub always: Vec<String>,
    pub tool: Option<ToolInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reply {
    Once,
    Always,
    Reject,
}

#[derive(Debug)]
pub enum Error {
    Rejected,
    Corrected(String),
    Denied(Ruleset),
    Pending(Box<Request>),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Rejected => {
                write!(f, "The user rejected permission to use this specific tool call.")
            }
            Error::Corrected(msg) => write!(
                f,
                "The user rejected permission to use this specific tool call with the following feedback: {}",
                msg
            ),
            Error::Denied(ruleset) => write!(
                f,
                "The user has specified a rule which prevents you from using this specific tool call. Here are some of the relevant rules {}",
                serde_json::to_string(ruleset).unwrap_or_else(|_| "[]".to_string())
            ),
            Error::Pending(_) => write!(f, "Permission requires user approval."),
        }
    }
}

impl std::error::Error for Error {}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> String {
    id::ascending(id::Prefix::Permission, None)
        .unwrap_or_else(|_| format!("permission-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed)))
}

#[derive(Default)]
struct State {
    pending: HashMap<String, Request>,
    approved: Ruleset,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

pub fn list() -> Vec<Request> {
    STATE.lock().ok().map(|s| s.pending.values().cloned().collect()).unwrap_or_default()
}

pub fn ask(mut req: Request, ruleset: &Ruleset) -> Result<(), Error> {
    for pat in &req.patterns {
        let rule = evaluate(&req.permission, pat, &[ruleset.clone(), approved_rules()]);

        match rule.action {
            Action::Allow => {}

            Action::Deny => {
                let relevant = ruleset
                    .iter()
                    .filter(|r| wildcard_match(&req.permission, &r.permission))
                    .cloned()
                    .collect::<Vec<_>>();
                return Err(Error::Denied(relevant));
            }

            Action::Ask => {
                if req.id.is_empty() {
                    req.id = next_id();
                }

                let mut lock = STATE.lock().map_err(|_| Error::Rejected)?;
                lock.pending.insert(req.id.clone(), req.clone());
                return Err(Error::Pending(Box::new(req)));
            }
        }
    }
    Ok(())
}

fn approved_rules() -> Ruleset {
    STATE.lock().ok().map(|s| s.approved.clone()).unwrap_or_default()
}

pub fn reply(
    request_id: &str,
    reply: Reply,
    message: Option<String>,
) -> Result<Option<Request>, Error> {
    let mut lock = STATE.lock().map_err(|_| Error::Rejected)?;
    let existing = lock.pending.remove(request_id);

    let Some(req) = existing else {
        return Ok(None);
    };

    match reply {
        Reply::Reject => {
            if let Some(msg) = message {
                Err(Error::Corrected(msg))
            } else {
                Err(Error::Rejected)
            }
        }

        Reply::Once => Ok(Some(req)),

        Reply::Always => {
            for pat in &req.always {
                lock.approved.push(Rule {
                    permission: req.permission.clone(),
                    pattern: pat.clone(),
                    action: Action::Allow,
                });
            }
            Ok(Some(req))
        }
    }
}

pub fn reset() {
    if let Ok(mut s) = STATE.lock() {
        s.pending.clear();
        s.approved.clear();
    }
}

pub fn expand_home(pattern: &str) -> String {
    expand(pattern)
}

pub fn home_dir() -> PathBuf {
    global::paths().home.clone()
}

#[cfg(test)]
#[path = "next_tests.rs"]
mod next_tests;
