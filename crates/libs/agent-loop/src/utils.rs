#[cfg(test)]
use regex::{Regex, RegexSet};
#[cfg(test)]
use std::sync::LazyLock;

#[cfg(test)]
pub(crate) static SENSITIVE_KEY_PATTERNS: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new([
        r"(?i)token",
        r"(?i)api[_-]?key",
        r"(?i)password",
        r"(?i)secret",
        r"(?i)user[_-]?key",
        r"(?i)bearer",
        r"(?i)credential",
    ])
    .unwrap()
});

#[cfg(test)]
pub(crate) static TOOL_FILE_PATH_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)(?:file_path|path)\s*[:=]\s*"([^"]+)""#).unwrap());

pub use agent_util::credentials::scrub_credentials;
