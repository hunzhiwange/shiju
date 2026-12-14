pub(crate) mod allowlist;
mod path_utils;
mod risk;
mod shell_lexer;
mod shell_redirect;
mod types;

pub use types::{AutonomyLevel, CommandRiskLevel, QuoteState, ShellRedirectPolicy, ToolOperation};

use std::path::{Path, PathBuf};

use config_security::{BashPolicyChecksConfig, BashSecurityConfig};

use crate::shell::ast::parse_command;
use crate::shell::compound::CompoundCommandAnalyzer;
use crate::shell::path::{PathCheckResult, check_path_constraints};
use crate::shell::permissions::{
    Permission, PermissionContext, PermissionMode, PermissionResult, PermissionRule, RuleAction,
    RuleCondition, RuleEngine, RulePattern,
};
use crate::shell::readonly::check_readonly_constraints;
use allowlist::is_allowlist_entry_match;
use path_utils::expand_user_path;
use risk::classify_command_risk;
use shell_lexer::{
    contains_unquoted_char, contains_unquoted_shell_variable_expansion,
    contains_unquoted_single_ampersand, skip_env_assignments, split_unquoted_segments,
    strip_wrapping_quotes,
};
use shell_redirect::strip_supported_redirects;
#[derive(Debug, Clone)]
pub struct SecurityPolicy {
    pub bash_security_enabled: bool,
    pub bash_security: BashSecurityConfig,
    pub autonomy: AutonomyLevel,
    pub workspace_dir: PathBuf,
    pub workspace_only: bool,
    pub allowed_commands: Vec<String>,
    pub forbidden_paths: Vec<String>,
    pub allowed_roots: Vec<PathBuf>,
    pub require_approval_for_medium_risk: bool,
    pub block_high_risk_commands: bool,
    pub shell_redirect_policy: ShellRedirectPolicy,
    pub shell_env_passthrough: Vec<String>,
    pub allow_unsafe_shell_patterns: bool,
}

impl Default for SecurityPolicy {
    fn default() -> Self {
        let bash_security = BashSecurityConfig { enabled: true, ..BashSecurityConfig::default() };
        Self {
            bash_security_enabled: true,
            bash_security,
            autonomy: AutonomyLevel::Supervised,
            workspace_dir: PathBuf::from("."),
            workspace_only: true,
            allowed_commands: vec![
                "git".into(),
                "npm".into(),
                "cargo".into(),
                "ls".into(),
                "cat".into(),
                "grep".into(),
                "find".into(),
                "echo".into(),
                "pwd".into(),
                "wc".into(),
                "head".into(),
                "tail".into(),
                "date".into(),
            ],
            forbidden_paths: vec![
                "/etc".into(),
                "/root".into(),
                "/home".into(),
                "/usr".into(),
                "/bin".into(),
                "/sbin".into(),
                "/lib".into(),
                "/opt".into(),
                "/boot".into(),
                "/dev".into(),
                "/proc".into(),
                "/sys".into(),
                "/var".into(),
                "/tmp".into(),
                "~/.ssh".into(),
                "~/.gnupg".into(),
                "~/.aws".into(),
                "~/.config".into(),
            ],
            allowed_roots: Vec::new(),
            require_approval_for_medium_risk: true,
            block_high_risk_commands: true,
            shell_redirect_policy: ShellRedirectPolicy::Block,
            shell_env_passthrough: vec![],
            allow_unsafe_shell_patterns: false,
        }
    }
}

impl SecurityPolicy {
    fn bash_checks_enabled(&self) -> bool {
        self.bash_security_enabled && self.bash_security.enabled
    }

    fn policy_check_enabled(&self, check: impl FnOnce(&BashPolicyChecksConfig) -> bool) -> bool {
        self.bash_checks_enabled()
            && self.bash_security.policy.enabled
            && check(&self.bash_security.policy)
    }

    pub fn bash_forbidden_paths_enabled(&self) -> bool {
        self.policy_check_enabled(|policy| policy.forbidden_paths)
    }

    pub fn bash_redirects_enabled(&self) -> bool {
        self.policy_check_enabled(|policy| policy.redirects)
    }

    pub fn apply_shell_redirect_policy(&self, command: &str) -> String {
        if !self.bash_redirects_enabled() {
            return command.to_string();
        }
        match self.shell_redirect_policy {
            ShellRedirectPolicy::Allow => command.to_string(),
            ShellRedirectPolicy::Block => command.to_string(),
            ShellRedirectPolicy::Strip => strip_supported_redirects(command),
        }
    }

    pub fn command_risk_level(&self, command: &str) -> CommandRiskLevel {
        classify_command_risk(command)
    }

    pub fn validate_command_execution(
        &self,
        command: &str,
        approved: bool,
    ) -> Result<CommandRiskLevel, String> {
        let effective_command = self.apply_shell_redirect_policy(command);
        let context = PermissionContext {
            autonomy: self.autonomy,
            in_sandbox: false,
            mode: PermissionMode::Normal,
            approved,
            workspace_dir: self.workspace_dir.clone(),
            allowed_roots: self.allowed_roots.clone(),
        };

        match self.check_shell_permission(&effective_command, &context).permission {
            Some(Permission::Allow) => Ok(self.command_risk_level(&effective_command)),
            Some(Permission::Deny { reason }) => {
                if reason.contains("not allowed") || reason.contains("blocked") {
                    Err(reason)
                } else {
                    Err(format!("Command not allowed: {reason}"))
                }
            }
            Some(Permission::Ask { reason, warning }) => Err(match warning {
                Some(warning) => format!("{reason}. {warning}"),
                None => reason,
            }),
            None => Err("Shell permission check returned no decision".into()),
        }
    }

    pub fn check_shell_permission(
        &self,
        command: &str,
        context: &PermissionContext,
    ) -> PermissionResult {
        if !self.bash_checks_enabled() {
            return PermissionResult::allow();
        }
        if self.policy_check_enabled(|policy| policy.redirects)
            && self.shell_redirect_policy == ShellRedirectPolicy::Strip
            && !self.allow_unsafe_shell_patterns
            && (contains_unquoted_char(command, '>') || contains_unquoted_char(command, '<'))
        {
            return PermissionResult::deny("Command blocked: unsupported shell redirection");
        }
        let parsed = parse_command(command);
        if self.autonomy == AutonomyLevel::ReadOnly
            && !check_readonly_constraints(&parsed).is_readonly()
        {
            return PermissionResult::deny(format!(
                "Command not allowed by security policy: {command}"
            ));
        }
        if self.policy_check_enabled(|policy| policy.unsafe_shell_patterns)
            && !self.allow_unsafe_shell_patterns
            && contains_unquoted_shell_variable_expansion(command)
        {
            return PermissionResult::deny(format!(
                "Command not allowed by security policy: {command}"
            ));
        }

        let engine = self.build_rule_engine();
        let result =
            CompoundCommandAnalyzer::analyze(&parsed, &engine, context).into_permission_result();
        match result.permission {
            Some(Permission::Allow) => {}
            _ => return result,
        }

        if self.policy_check_enabled(|policy| policy.workspace_paths) && self.workspace_only
            && let PathCheckResult::Blocked { path, reason } =
                check_path_constraints(&parsed, &context.workspace_dir, &context.allowed_roots)
            {
                return PermissionResult::deny(format!(
                    "Path blocked by security policy: {} ({reason})",
                    path.display()
                ));
            }

        let risk = self.command_risk_level(command);
        if self.policy_check_enabled(|policy| policy.risk) && risk == CommandRiskLevel::High {
            if self.block_high_risk_commands {
                return PermissionResult::deny(
                    "Command blocked: high-risk command is disallowed by policy",
                );
            }
            if context.autonomy == AutonomyLevel::Supervised && !context.approved {
                return PermissionResult::ask(
                    "Command requires explicit approval (approved=true): high-risk operation",
                    crate::shell::permissions::warning::get_destructive_warning(&parsed),
                );
            }
        }

        if self.policy_check_enabled(|policy| policy.risk)
            && risk == CommandRiskLevel::Medium
            && context.autonomy == AutonomyLevel::Supervised
            && self.require_approval_for_medium_risk
            && !context.approved
        {
            return PermissionResult::ask(
                "Command requires explicit approval (approved=true): medium-risk operation",
                crate::shell::permissions::warning::get_destructive_warning(&parsed),
            );
        }

        PermissionResult::allow().with_findings(result.security_findings)
    }

    fn build_rule_engine(&self) -> RuleEngine {
        let strict = !self.allow_unsafe_shell_patterns || self.autonomy != AutonomyLevel::Full;
        let mut engine = RuleEngine::new_with_config(
            strict,
            self.policy_check_enabled(|policy| policy.command_rules),
            &self.bash_security.validators,
        )
        .with_legacy_allowlist(self.allowed_commands.clone());

        for entry in &self.allowed_commands {
            let entry = strip_wrapping_quotes(entry).trim();
            if entry.is_empty() {
                continue;
            }
            engine.push_rule(PermissionRule {
                action: RuleAction::Allow,
                pattern: RulePattern::Exact { command: entry.to_string() },
                condition: None,
                reason: format!("legacy allowlist entry: {entry}"),
            });
            engine.push_rule(PermissionRule {
                action: RuleAction::Allow,
                pattern: RulePattern::Prefix { command: entry.to_string() },
                condition: None,
                reason: format!("legacy allowlist prefix: {entry}"),
            });
        }

        if self.policy_check_enabled(|policy| policy.risk)
            && self.autonomy == AutonomyLevel::Supervised
            && self.require_approval_for_medium_risk
        {
            for command in ["touch", "mkdir", "cp", "mv", "chmod", "chown"] {
                engine.push_rule(PermissionRule {
                    action: RuleAction::Ask,
                    pattern: RulePattern::Prefix { command: command.into() },
                    condition: Some(RuleCondition::NotHasArgument { arg: "--help".into() }),
                    reason:
                        "Command requires explicit approval (approved=true): medium-risk operation"
                            .into(),
                });
            }
        }

        engine
    }

    pub fn is_command_allowed(&self, command: &str) -> bool {
        if !self.bash_checks_enabled() {
            return true;
        }
        tracing::info!(
            command = %command,
            allow_unsafe_shell_patterns = self.allow_unsafe_shell_patterns,
            autonomy = ?self.autonomy,
            "is_command_allowed: checking"
        );

        if self.autonomy == AutonomyLevel::ReadOnly
            && !check_readonly_constraints(&parse_command(command)).is_readonly()
        {
            tracing::warn!(
                command = %command,
                autonomy = ?self.autonomy,
                "is_command_allowed: blocked by read-only autonomy"
            );
            return false;
        }

        if self.policy_check_enabled(|policy| policy.unsafe_shell_patterns)
            && !self.allow_unsafe_shell_patterns
        {
            if command.contains('`')
                || contains_unquoted_shell_variable_expansion(command)
                || command.contains("<(")
                || command.contains(">(")
            {
                tracing::warn!(
                    command = %command,
                    has_backtick = command.contains('`'),
                    has_var_expansion = contains_unquoted_shell_variable_expansion(command),
                    has_process_sub_in = command.contains("<("),
                    has_process_sub_out = command.contains(">("),
                    "is_command_allowed: blocked by subshell/variable expansion"
                );
                return false;
            }

            if command.split_whitespace().any(|w| w == "tee" || w.ends_with("/tee")) {
                tracing::warn!(command = %command, "is_command_allowed: blocked by tee command");
                return false;
            }

            if contains_unquoted_single_ampersand(command) {
                tracing::warn!(command = %command, "is_command_allowed: blocked by single ampersand");
                return false;
            }
        } else if self.policy_check_enabled(|policy| policy.unsafe_shell_patterns) {
            tracing::debug!(command = %command, "is_command_allowed: unsafe patterns allowed, skipping hardcoded checks");
        }

        if self.policy_check_enabled(|policy| policy.redirects)
            && !self.allow_unsafe_shell_patterns
            && (contains_unquoted_char(command, '>') || contains_unquoted_char(command, '<'))
        {
            tracing::warn!(
                command = %command,
                has_gt = contains_unquoted_char(command, '>'),
                has_lt = contains_unquoted_char(command, '<'),
                "is_command_allowed: blocked by redirect operators"
            );
            return false;
        }

        if !self.policy_check_enabled(|policy| policy.command_rules) {
            return true;
        }

        let segments = split_unquoted_segments(command);
        for segment in &segments {
            let cmd_part = skip_env_assignments(segment);

            let mut words = cmd_part.split_whitespace();
            let executable = strip_wrapping_quotes(words.next().unwrap_or("")).trim();
            let base_cmd = executable.rsplit('/').next().unwrap_or("");

            if base_cmd.is_empty() {
                continue;
            }

            if !self
                .allowed_commands
                .iter()
                .any(|allowed| is_allowlist_entry_match(allowed, executable, base_cmd))
            {
                tracing::warn!(
                    command = %command,
                    segment = %segment,
                    executable = %executable,
                    base_cmd = %base_cmd,
                    allowed_commands = ?self.allowed_commands,
                    "is_command_allowed: blocked by allowlist"
                );
                return false;
            }

            let args: Vec<String> = words.map(|w| w.to_ascii_lowercase()).collect();
            if !self.is_args_safe(base_cmd, &args) {
                tracing::warn!(
                    command = %command,
                    segment = %segment,
                    base_cmd = %base_cmd,
                    args = ?args,
                    "is_command_allowed: blocked by args safety check"
                );
                return false;
            }
        }

        let has_cmd = segments.iter().any(|s| {
            let s = skip_env_assignments(s.trim());
            s.split_whitespace().next().is_some_and(|w| !w.is_empty())
        });

        if !has_cmd {
            tracing::warn!(command = %command, "is_command_allowed: no valid command found");
        }

        has_cmd
    }

    fn is_args_safe(&self, base: &str, args: &[String]) -> bool {
        if self.allow_unsafe_shell_patterns {
            return true;
        }
        let base = base.to_ascii_lowercase();
        match base.as_str() {
            "find" => !args.iter().any(|arg| arg == "-exec" || arg == "-ok"),
            "git" => !args.iter().any(|arg| {
                arg == "config"
                    || arg.starts_with("config.")
                    || arg == "alias"
                    || arg.starts_with("alias.")
                    || arg == "-c"
            }),
            _ => true,
        }
    }

    pub fn forbidden_path_argument(&self, command: &str) -> Option<String> {
        let workspace_paths_enabled =
            self.policy_check_enabled(|policy| policy.workspace_paths) && self.workspace_only;
        if !workspace_paths_enabled && !self.bash_forbidden_paths_enabled() {
            return None;
        }
        if workspace_paths_enabled {
            if let Some(path) = allowlist::find_forbidden_path_argument(command, |path| {
                !Path::new(path)
                    .components()
                    .any(|component| matches!(component, std::path::Component::ParentDir))
            }) {
                return Some(path);
            }
            let parsed = parse_command(command);
            if let PathCheckResult::Blocked { path, .. } =
                check_path_constraints(&parsed, &self.workspace_dir, &self.allowed_roots)
            {
                return Some(path.display().to_string());
            }
        }
        if !self.bash_forbidden_paths_enabled() {
            return None;
        }
        allowlist::find_forbidden_path_argument(command, |path| {
            if path.starts_with('~') && path != "~" && !path.starts_with("~/") {
                return false;
            }
            let expanded = normalize_path(&expand_user_path(path));
            !self
                .forbidden_paths
                .iter()
                .map(|forbidden| normalize_path(&expand_user_path(forbidden)))
                .any(|forbidden| expanded.starts_with(forbidden))
        })
    }

    pub fn is_path_allowed(&self, path: &str) -> bool {
        if path.contains('\0') {
            return false;
        }

        if Path::new(path).components().any(|c| matches!(c, std::path::Component::ParentDir)) {
            return false;
        }

        let lower = path.to_lowercase();
        if lower.contains("..%2f") || lower.contains("%2f..") {
            return false;
        }

        if path.starts_with('~') && path != "~" && !path.starts_with("~/") {
            return false;
        }

        let expanded_path = expand_user_path(path);

        if expanded_path.is_absolute() {
            return self.is_resolved_path_allowed(&normalize_path(&expanded_path));
        }

        for forbidden in &self.forbidden_paths {
            let forbidden_path = expand_user_path(forbidden);
            if expanded_path.starts_with(forbidden_path) {
                return false;
            }
        }

        true
    }

    pub fn is_resolved_path_allowed(&self, resolved: &Path) -> bool {
        let normalized_resolved = normalize_path(resolved);
        let normalized_workspace = normalize_path(&self.workspace_dir);
        if !normalized_workspace.as_os_str().is_empty()
            && normalized_resolved.starts_with(&normalized_workspace)
        {
            return true;
        }

        let workspace_root =
            self.workspace_dir.canonicalize().unwrap_or_else(|_| self.workspace_dir.clone());
        if !workspace_root.as_os_str().is_empty() && resolved.starts_with(&workspace_root) {
            return true;
        }

        for root in &self.allowed_roots {
            let normalized_root = normalize_path(root);
            if !normalized_root.as_os_str().is_empty()
                && normalized_resolved.starts_with(&normalized_root)
            {
                return true;
            }

            let canonical = root.canonicalize().unwrap_or_else(|_| root.clone());
            if !canonical.as_os_str().is_empty() && resolved.starts_with(&canonical) {
                return true;
            }
        }

        for forbidden in &self.forbidden_paths {
            let forbidden_path = expand_user_path(forbidden);
            if resolved.starts_with(&forbidden_path) {
                return false;
            }
        }

        if !self.workspace_only {
            return true;
        }

        false
    }

    pub fn permits_mounted_skill_read(&self, requested: &Path, resolved: &Path) -> bool {
        let Some(requested_text) = requested.to_str() else { return false };
        let lower = requested_text.to_ascii_lowercase();
        requested.is_absolute()
            && resolved.is_absolute()
            && !lower.contains("..%2f")
            && !lower.contains("%2f..")
            && !self.forbidden_paths.iter().any(|rule| {
                if matches!(rule.as_str(), "/home" | "/tmp" | "/var") {
                    return false;
                }
                let forbidden = expand_user_path(rule);
                !forbidden.as_os_str().is_empty()
                    && (requested.starts_with(&forbidden)
                        || resolved.starts_with(&forbidden)
                        || forbidden.canonicalize().is_ok_and(|root| resolved.starts_with(root)))
            })
    }

    pub fn resolved_path_violation_message(&self, resolved: &Path) -> String {
        let guidance = if self.allowed_roots.is_empty() {
            "Add the directory to [autonomy].allowed_roots (for example: allowed_roots = [\"/absolute/path\"]), or move the file into the workspace."
        } else {
            "Add a matching parent directory to [autonomy].allowed_roots, or move the file into the workspace."
        };

        format!("Resolved path escapes workspace allowlist: {}. {}", resolved.display(), guidance)
    }

    pub fn can_act(&self) -> bool {
        self.autonomy != AutonomyLevel::ReadOnly
    }

    pub fn enforce_tool_operation(
        &self,
        operation: ToolOperation,
        operation_name: &str,
    ) -> Result<(), String> {
        match operation {
            ToolOperation::Read => Ok(()),
            ToolOperation::Act => {
                if !self.can_act() {
                    return Err(format!(
                        "Security policy: read-only mode, cannot perform '{operation_name}'"
                    ));
                }

                Ok(())
            }
        }
    }

    pub fn from_config(
        autonomy_config: &config_security::AutonomyConfig,
        workspace_dir: &Path,
    ) -> Self {
        let bash_security = BashSecurityConfig { enabled: true, ..BashSecurityConfig::default() };
        Self::from_autonomy_config(autonomy_config, workspace_dir, bash_security)
    }

    pub fn from_configs(
        autonomy_config: &config_security::AutonomyConfig,
        security_config: &config_security::SecurityConfig,
        workspace_dir: &Path,
    ) -> Self {
        Self::from_autonomy_config(autonomy_config, workspace_dir, security_config.bash.clone())
    }

    fn from_autonomy_config(
        autonomy_config: &config_security::AutonomyConfig,
        workspace_dir: &Path,
        bash_security: BashSecurityConfig,
    ) -> Self {
        Self {
            bash_security_enabled: bash_security.enabled,
            bash_security,
            autonomy: autonomy_config.level,
            workspace_dir: workspace_dir.to_path_buf(),
            workspace_only: autonomy_config.workspace_only,
            allowed_commands: autonomy_config.allowed_commands.clone(),
            forbidden_paths: autonomy_config.forbidden_paths.clone(),
            allowed_roots: autonomy_config
                .allowed_roots
                .iter()
                .map(|root| {
                    let expanded = expand_user_path(root);
                    if expanded.is_absolute() { expanded } else { workspace_dir.join(expanded) }
                })
                .collect(),
            require_approval_for_medium_risk: autonomy_config.require_approval_for_medium_risk,
            block_high_risk_commands: autonomy_config.block_high_risk_commands,
            shell_redirect_policy: autonomy_config.shell_redirect_policy,
            shell_env_passthrough: autonomy_config.shell_env_passthrough.clone(),
            allow_unsafe_shell_patterns: autonomy_config.allow_unsafe_shell_patterns,
        }
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = if path.is_absolute() {
        PathBuf::from(std::path::Component::RootDir.as_os_str())
    } else {
        PathBuf::new()
    };

    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            std::path::Component::RootDir => {
                normalized = PathBuf::from(std::path::Component::RootDir.as_os_str());
            }
            std::path::Component::Normal(part) => normalized.push(part),
            std::path::Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
        }
    }

    normalized
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "legacy_security_tests/mod.rs"]
mod legacy_security_tests;
