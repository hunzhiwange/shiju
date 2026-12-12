//! 安全设置的局部更新与配置映射。
use crate::security_state::{SecurityListKind, SecuritySettingsState};
use crate::security_message::Message;
pub use crate::security_config::apply_security_settings_to_config;

fn parse_optional_u64(input: &str, field: &str) -> Result<Option<u64>, String> {
    let value = input.trim();
    if value.is_empty() {
        return Ok(None);
    }
    value.parse::<u64>().map(Some).map_err(|_| format!("{field} 必须是非负整数"))
}

fn parse_optional_f64(input: &str, field: &str) -> Result<Option<f64>, String> {
    let value = input.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let parsed = value.parse::<f64>().map_err(|_| format!("{field} 必须是数字"))?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return Err(format!("{field} 必须大于 0"));
    }
    Ok(Some(parsed))
}

fn save_security_settings(state: &mut SecuritySettingsState) -> bool {
    state.save_error = None;
    true
}

fn add_list_item(state: &mut SecuritySettingsState, kind: SecurityListKind) -> bool {
    let value = state.list_editor.draft(kind).trim().to_string();
    if value.is_empty() {
        state.save_error = Some("列表项不能为空".to_string());
        return false;
    }
    if state.list(kind).iter().any(|item| item == &value) {
        state.save_error = Some(format!("列表项已存在：{value}"));
        return false;
    }

    state.list_mut(kind).push(value);
    state.list_editor.set_draft(kind, String::new());
    save_security_settings(state)
}

fn remove_list_item(state: &mut SecuritySettingsState, kind: SecurityListKind, index: usize) -> bool {
    if !state.list_editor.is_remove_pending(kind, index) {
        return false;
    }
    state.list_editor.cancel_remove();
    if index >= state.list(kind).len() {
        state.save_error = Some("要删除的列表项不存在".to_string());
        return false;
    }
    state.list_mut(kind).remove(index);
    save_security_settings(state)
}

/// 更新页面状态，返回是否需要保存配置。
pub fn update(state: &mut SecuritySettingsState, message: Message) -> bool {
    match message {
        // Bash 命令执行前安全检查开关变更
        Message::SecurityBashSecurityEnabledToggled(v) => {
            state.bash.enabled = v;
            save_security_settings(state)
        }
        Message::SecurityBashPolicyCheckToggled(check, v) => {
            use crate::security_message::BashPolicyCheck;
            let policy = &mut state.bash.policy;
            match check {
                BashPolicyCheck::Enabled => policy.enabled = v,
                BashPolicyCheck::UnsafeShellPatterns => policy.unsafe_shell_patterns = v,
                BashPolicyCheck::CommandRules => policy.command_rules = v,
                BashPolicyCheck::WorkspacePaths => policy.workspace_paths = v,
                BashPolicyCheck::ForbiddenPaths => policy.forbidden_paths = v,
                BashPolicyCheck::Risk => policy.risk = v,
                BashPolicyCheck::Redirects => policy.redirects = v,
            }
            save_security_settings(state)
        }
        Message::SecurityBashValidatorCheckToggled(check, v) => {
            use crate::security_message::BashValidatorCheck;
            let validators = &mut state.bash.validators;
            match check {
                BashValidatorCheck::Enabled => validators.enabled = v,
                BashValidatorCheck::EmptyCommand => validators.empty_command = v,
                BashValidatorCheck::Heredoc => validators.heredoc = v,
                BashValidatorCheck::GitCommit => validators.git_commit = v,
                BashValidatorCheck::Jq => validators.jq = v,
                BashValidatorCheck::Metacharacters => validators.metacharacters = v,
                BashValidatorCheck::DangerousVars => validators.dangerous_vars = v,
                BashValidatorCheck::Substitution => validators.substitution = v,
                BashValidatorCheck::Redirection => validators.redirection = v,
                BashValidatorCheck::NewlineInjection => validators.newline_injection = v,
                BashValidatorCheck::IfsInjection => validators.ifs_injection = v,
                BashValidatorCheck::ProcEnviron => validators.proc_environ = v,
                BashValidatorCheck::Malformed => validators.malformed = v,
                BashValidatorCheck::ObfuscatedFlags => validators.obfuscated_flags = v,
                BashValidatorCheck::Backslash => validators.backslash = v,
                BashValidatorCheck::BraceExpansion => validators.brace_expansion = v,
                BashValidatorCheck::UnicodeWhitespace => validators.unicode_whitespace = v,
                BashValidatorCheck::HashComment => validators.hash_comment = v,
                BashValidatorCheck::CommentQuoteDesync => validators.comment_quote_desync = v,
                BashValidatorCheck::QuotedNewline => validators.quoted_newline = v,
                BashValidatorCheck::ZshDangerous => validators.zsh_dangerous = v,
                BashValidatorCheck::ControlChars => validators.control_chars = v,
            }
            save_security_settings(state)
        }

        Message::SecurityTabSelected(tab) => {
            state.active_tab = tab;
            false
        }

        Message::SecurityListDraftChanged(kind, value) => {
            state.list_editor.set_draft(kind, value);
            state.save_error = None;
            false
        }

        Message::SecurityListAdd(kind) => add_list_item(state, kind),

        Message::SecurityListRemoveRequested(kind, index) => {
            if index < state.list(kind).len() {
                state.list_editor.request_remove(kind, index);
            }
            false
        }

        Message::SecurityListRemoveConfirmed(kind, index) => {
            remove_list_item(state, kind, index)
        }

        Message::SecurityListRemoveCanceled => {
            state.list_editor.cancel_remove();
            false
        }

        // 沙箱启用状态变更
        Message::SecuritySandboxEnabledChanged(enabled) => {
            state.sandbox_enabled = enabled;
            save_security_settings(state)
        }

        // 内存限制变更（32 MB - 64 GB）
        Message::SecurityResourcesMaxMemoryMbChanged(v) => {
            state.resources_max_memory_mb = v.clamp(32, 65_536);
            save_security_settings(state)
        }

        // CPU 时间限制变更（1 秒 - 24 小时）
        Message::SecurityResourcesMaxCpuTimeSecondsChanged(v) => {
            state.resources_max_cpu_time_seconds = v.clamp(1, 86_400);
            save_security_settings(state)
        }

        // 子进程数限制变更（1 - 10000）
        Message::SecurityResourcesMaxSubprocessesChanged(v) => {
            state.resources_max_subprocesses = v.clamp(1, 10_000);
            save_security_settings(state)
        }

        // 内存监控开关变更
        Message::SecurityResourcesMemoryMonitoringToggled(v) => {
            state.resources_memory_monitoring = v;
            save_security_settings(state)
        }

        // 审计启用开关变更
        Message::SecurityAuditEnabledToggled(v) => {
            state.audit_enabled = v;
            save_security_settings(state)
        }

        // 审计日志路径变更
        Message::SecurityAuditLogPathChanged(v) => {
            state.audit_log_path = v;
            save_security_settings(state)
        }

        // 审计日志大小限制变更（1 MB - 10 GB）
        Message::SecurityAuditMaxSizeMbChanged(v) => {
            state.audit_max_size_mb = v.clamp(1, 10_000);
            save_security_settings(state)
        }

        // 审计事件签名开关变更
        Message::SecurityAuditSignEventsToggled(v) => {
            state.audit_sign_events = v;
            save_security_settings(state)
        }

        // 系统调用异常检测启用开关变更
        Message::SecuritySyscallAnomalyEnabledToggled(v) => {
            state.syscall_anomaly_enabled = v;
            save_security_settings(state)
        }

        // 系统调用异常检测严格模式开关变更
        Message::SecuritySyscallAnomalyStrictModeToggled(v) => {
            state.syscall_anomaly_strict_mode = v;
            save_security_settings(state)
        }

        // 未知系统调用告警开关变更
        Message::SecuritySyscallAnomalyAlertOnUnknownSyscallToggled(v) => {
            state.syscall_anomaly_alert_on_unknown_syscall = v;
            save_security_settings(state)
        }

        // 每分钟最大拒绝事件数变更（1 - 10000）
        Message::SecuritySyscallAnomalyMaxDeniedEventsPerMinuteChanged(v) => {
            state.syscall_anomaly_max_denied_events_per_minute = v.clamp(1, 10_000);
            save_security_settings(state)
        }

        // 每分钟最大总事件数变更（1 - 100000）
        Message::SecuritySyscallAnomalyMaxTotalEventsPerMinuteChanged(v) => {
            state.syscall_anomaly_max_total_events_per_minute = v.clamp(1, 100_000);
            save_security_settings(state)
        }

        // 每分钟最大告警数变更（1 - 10000）
        Message::SecuritySyscallAnomalyMaxAlertsPerMinuteChanged(v) => {
            state.syscall_anomaly_max_alerts_per_minute = v.clamp(1, 10_000);
            save_security_settings(state)
        }

        // 告警冷却时间变更（1 秒 - 1 小时）
        Message::SecuritySyscallAnomalyAlertCooldownSecsChanged(v) => {
            state.syscall_anomaly_alert_cooldown_secs = v.clamp(1, 3600);
            save_security_settings(state)
        }

        // 系统调用异常日志路径变更
        Message::SecuritySyscallAnomalyLogPathChanged(v) => {
            state.syscall_anomaly_log_path = v;
            save_security_settings(state)
        }

        // 手动保存所有安全设置
        Message::SecuritySave => save_security_settings(state),

        // 打开帮助模态框
        Message::SecurityHelpOpen => {
            state.show_help_modal = true;
            false
        }

        // 关闭帮助模态框
        Message::SecurityHelpClose => {
            state.show_help_modal = false;
            false
        }

        Message::DockerImageChanged(value) => {
            state.docker.image = value;
            save_security_settings(state)
        }
        Message::DockerReadOnlyChanged(value) => {
            state.docker.read_only_rootfs = value;
            save_security_settings(state)
        }
        Message::DockerMountChanged(value) => {
            state.docker.mount_workspace = value;
            save_security_settings(state)
        }
        Message::DockerMemoryLimitChanged(value) => {
            state.docker_memory_mb = value;
            match parse_optional_u64(&state.docker_memory_mb, "Docker 内存限制") {
                Ok(limit) => { state.docker.memory_limit_mb = limit; save_security_settings(state) }
                Err(error) => { state.save_error = Some(error); false }
            }
        }
        Message::DockerCpuLimitChanged(value) => {
            state.docker_cpu_limit = value;
            match parse_optional_f64(&state.docker_cpu_limit, "Docker CPU 限制") {
                Ok(limit) => { state.docker.cpu_limit = limit; save_security_settings(state) }
                Err(error) => { state.save_error = Some(error); false }
            }
        }
        Message::CopyCode(_) | Message::OpenUrlExternal(_) | Message::AppendText(_) | Message::None => false,
    }
}
#[cfg(test)]
#[path = "security_update_tests.rs"]
mod security_tests;
