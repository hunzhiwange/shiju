use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct BashPolicyChecksConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub unsafe_shell_patterns: bool,
    #[serde(default = "default_true")]
    pub command_rules: bool,
    #[serde(default = "default_true")]
    pub workspace_paths: bool,
    #[serde(default = "default_true")]
    pub forbidden_paths: bool,
    #[serde(default = "default_true")]
    pub risk: bool,
    #[serde(default = "default_true")]
    pub redirects: bool,
}

impl Default for BashPolicyChecksConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            unsafe_shell_patterns: true,
            command_rules: true,
            workspace_paths: true,
            forbidden_paths: true,
            risk: true,
            redirects: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct BashValidatorChecksConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub empty_command: bool,
    #[serde(default = "default_true")]
    pub heredoc: bool,
    #[serde(default = "default_true")]
    pub git_commit: bool,
    #[serde(default = "default_true")]
    pub jq: bool,
    #[serde(default = "default_true")]
    pub metacharacters: bool,
    #[serde(default = "default_true")]
    pub dangerous_vars: bool,
    #[serde(default = "default_true")]
    pub substitution: bool,
    #[serde(default = "default_true")]
    pub redirection: bool,
    #[serde(default = "default_true")]
    pub newline_injection: bool,
    #[serde(default = "default_true")]
    pub ifs_injection: bool,
    #[serde(default = "default_true")]
    pub proc_environ: bool,
    #[serde(default = "default_true")]
    pub malformed: bool,
    #[serde(default = "default_true")]
    pub obfuscated_flags: bool,
    #[serde(default = "default_true")]
    pub backslash: bool,
    #[serde(default = "default_true")]
    pub brace_expansion: bool,
    #[serde(default = "default_true")]
    pub unicode_whitespace: bool,
    #[serde(default = "default_true")]
    pub hash_comment: bool,
    #[serde(default = "default_true")]
    pub comment_quote_desync: bool,
    #[serde(default)]
    pub quoted_newline: bool,
    #[serde(default = "default_true")]
    pub zsh_dangerous: bool,
    #[serde(default = "default_true")]
    pub control_chars: bool,
}

impl Default for BashValidatorChecksConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            empty_command: true,
            heredoc: true,
            git_commit: true,
            jq: true,
            metacharacters: true,
            dangerous_vars: true,
            substitution: true,
            redirection: true,
            newline_injection: true,
            ifs_injection: true,
            proc_environ: true,
            malformed: true,
            obfuscated_flags: true,
            backslash: true,
            brace_expansion: true,
            unicode_whitespace: true,
            hash_comment: true,
            comment_quote_desync: true,
            quoted_newline: false,
            zsh_dangerous: true,
            control_chars: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct BashSecurityConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub policy: BashPolicyChecksConfig,
    #[serde(default)]
    pub validators: BashValidatorChecksConfig,
}

fn default_true() -> bool {
    true
}

#[cfg(test)]
#[path = "bash_tests.rs"]
mod tests;
