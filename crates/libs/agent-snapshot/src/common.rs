#[cfg(not(target_arch = "wasm32"))]
use agent_log as log;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fmt;
use std::process::Output;
use std::sync::LazyLock;

#[cfg(not(target_arch = "wasm32"))]
pub(super) const PRUNE: &str = "7.days";

#[cfg(not(target_arch = "wasm32"))]
pub(super) static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    let mut tags = Map::new();
    tags.insert("service".to_string(), Value::String("snapshot".to_string()));
    log::create(Some(tags))
});

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Utf8(std::string::FromUtf8Error),
    Git(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{}", e),
            Error::Utf8(e) => write!(f, "{}", e),
            Error::Git(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Error::Io(value)
    }
}

impl From<std::string::FromUtf8Error> for Error {
    fn from(value: std::string::FromUtf8Error) -> Self {
        Error::Utf8(value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Patch {
    pub hash: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotDiffSummary {
    pub hash: String,
    pub files: Vec<String>,
    pub additions: i64,
    pub deletions: i64,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn extra<const N: usize>(pairs: [(&'static str, Value); N]) -> Map<String, Value> {
    let mut map = Map::new();
    for (key, value) in pairs {
        map.insert(key.to_string(), value);
    }
    map
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn extra_from_output<const N: usize>(
    out: &Output,
    base: [(&'static str, Value); N],
) -> Map<String, Value> {
    let mut map = extra(base);
    map.insert("exit_code".to_string(), Value::Number(out.status.code().unwrap_or(-1).into()));
    map.insert(
        "stdout".to_string(),
        Value::String(String::from_utf8_lossy(&out.stdout).to_string()),
    );
    map.insert(
        "stderr".to_string(),
        Value::String(String::from_utf8_lossy(&out.stderr).to_string()),
    );
    map
}
#[cfg(test)]
#[path = "common_tests.rs"]
mod common_tests;
