use super::{SecurityCategory, SecurityValidator, block, raw};
use crate::shell::ast::ParsedCommand;
use regex::Regex;
use std::sync::LazyLock;

static HEREDOC_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<<-?\s*([A-Za-z_][A-Za-z0-9_]*)").expect("valid heredoc regex"));
static QUOTED_HEREDOC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<<-?\s*(?:'[^'\n]+'|"[^"\n]+")"#).expect("valid quoted heredoc regex")
});

pub(super) struct HeredocValidator;

impl SecurityValidator for HeredocValidator {
    fn name(&self) -> &str {
        "heredoc"
    }

    fn validate(&self, cmd: &ParsedCommand) -> Vec<crate::shell::security::SecurityFinding> {
        let command = raw(cmd);
        if HEREDOC_RE.is_match(command) && !QUOTED_HEREDOC_RE.is_match(command) {
            return vec![block(
                SecurityCategory::DataExfiltration,
                "Unquoted heredoc marker allows variable expansion inside the heredoc body",
                Some("Use <<'EOF' or <<\"EOF\" for literal heredoc content"),
            )];
        }
        Vec::new()
    }
}
#[cfg(test)]
#[path = "heredoc_tests.rs"]
mod heredoc_tests;
