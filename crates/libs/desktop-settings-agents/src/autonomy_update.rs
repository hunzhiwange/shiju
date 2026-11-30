//! 自主性设置局部更新；返回值表示是否需要持久化。
use desktop_settings_security::app_init::state::{AutonomyListKind, AutonomySettingsState};
#[cfg(test)]
#[path = "autonomy_tests.rs"]
mod autonomy_tests;

pub fn apply_autonomy_settings_to_config(
    settings: &AutonomySettingsState,
    autonomy: &mut config_security::AutonomyConfig,
) {
    autonomy.level = settings.level;
    autonomy.workspace_only = settings.workspace_only;
    autonomy.allowed_commands = settings.allowed_commands.clone();
    autonomy.forbidden_paths = settings.forbidden_paths.clone();
    autonomy.require_approval_for_medium_risk = settings.require_approval_for_medium_risk;
    autonomy.block_high_risk_commands = settings.block_high_risk_commands;
    autonomy.shell_redirect_policy = settings.shell_redirect_policy;
    autonomy.shell_env_passthrough = settings.shell_env_passthrough.clone();
    autonomy.auto_approve = settings.auto_approve.clone();
    autonomy.always_ask = settings.always_ask.clone();
    autonomy.allowed_roots = settings.allowed_roots.clone();
}

#[cfg(test)]
fn config_list(
    config: &config_security::AutonomyConfig,
    kind: AutonomyListKind,
) -> &[String] {
    match kind {
        AutonomyListKind::AllowedCommands => &config.allowed_commands,
        AutonomyListKind::ForbiddenPaths => &config.forbidden_paths,
        AutonomyListKind::ShellEnvPassthrough => &config.shell_env_passthrough,
        AutonomyListKind::AutoApprove => &config.auto_approve,
        AutonomyListKind::AlwaysAsk => &config.always_ask,
        AutonomyListKind::AllowedRoots => &config.allowed_roots,
    }
}

fn is_valid_environment_name(value: &str) -> bool {
    let mut bytes = value.bytes();
    matches!(bytes.next(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_'))
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn add_list_item(
    settings: &mut AutonomySettingsState,
    kind: AutonomyListKind,
    value: String,
) -> bool {
    let error = if value.is_empty() {
        Some("列表项不能为空".to_string())
    } else if kind == AutonomyListKind::ShellEnvPassthrough && !is_valid_environment_name(&value) {
        Some("环境变量名必须匹配 [A-Za-z_][A-Za-z0-9_]*".to_string())
    } else if settings.list(kind).iter().any(|item| item == &value) {
        Some("该列表项已存在".to_string())
    } else {
        None
    };

    if let Some(error) = error {
        settings.save_error_translation =
            Some(desktop_i18n::format::Message::new(error.clone(), vec![]));
        settings.save_error = Some(error);
        return false;
    }

    settings.list_mut(kind).push(value);
    settings.save_error = None;
    settings.save_error_translation = None;
    true
}

fn remove_list_item(settings: &mut AutonomySettingsState, kind: AutonomyListKind, index: usize) -> bool {
    if !settings.list_editor.is_remove_pending(kind, index) {
        return false;
    }
    settings.list_editor.cancel_remove();
    if index >= settings.list(kind).len() {
        settings.save_error_translation =
            Some(desktop_i18n::format::Message::new("要删除的列表项不存在", vec![]));
        settings.save_error = Some("要删除的列表项不存在".to_string());
        return false;
    }

    settings.list_mut(kind).remove(index);
    settings.save_error = None;
    settings.save_error_translation = None;
    true
}

/// 更新本域状态；返回 true 时由壳按既有配置入口持久化。
pub fn update(settings: &mut AutonomySettingsState, message: crate::autonomy_message::Message) -> bool {
    match message {
        crate::autonomy_message::Message::AutonomyTabSelected(tab) => {
            settings.active_tab = tab;
            settings.list_editor.suggestions_open = None;
            false
        }

        // 自主性级别变更
        crate::autonomy_message::Message::AutonomyLevelChanged(v) => {
            settings.level = v;
            settings.save_error = None;
            settings.save_error_translation = None;
            true
        }

        // 工作空间限制开关
        crate::autonomy_message::Message::AutonomyWorkspaceOnlyToggled(v) => {
            settings.workspace_only = v;
            settings.save_error = None;
            settings.save_error_translation = None;
            true
        }

        crate::autonomy_message::Message::AutonomyListDraftChanged(kind, value) => {
            if kind.has_suggestions() && !value.trim().is_empty() {
                settings.list_editor.suggestions_open = Some(kind);
            }
            settings.list_editor.set_draft(kind, value);
            settings.save_error = None;
            settings.save_error_translation = None;
            false
        }

        crate::autonomy_message::Message::AutonomyListAdd(kind) => {
            let value = settings.list_editor.draft(kind).trim().to_owned();
            if !add_list_item(settings, kind, value) {
                return false;
            }
            settings.list_editor.set_draft(kind, String::new());
            true
        }

        crate::autonomy_message::Message::AutonomyListSuggestionsToggled(kind) => {
            let open = &mut settings.list_editor.suggestions_open;
            *open = (*open != Some(kind)).then_some(kind);
            false
        }

        crate::autonomy_message::Message::AutonomySuggestedItemAdded(kind, value) => {
            add_list_item(settings, kind, value)
        }

        crate::autonomy_message::Message::AutonomyListRemoveRequested(kind, index) => {
            if index < settings.list(kind).len() {
                settings.list_editor.request_remove(kind, index);
            }
            false
        }

        crate::autonomy_message::Message::AutonomyListRemoveConfirmed(kind, index) => {
            remove_list_item(settings, kind, index)
        }

        crate::autonomy_message::Message::AutonomyListRemoveCanceled => {
            settings.list_editor.cancel_remove();
            false
        }

        // 中等风险审批开关
        crate::autonomy_message::Message::AutonomyRequireApprovalForMediumRiskToggled(v) => {
            settings.require_approval_for_medium_risk = v;
            settings.save_error = None;
            settings.save_error_translation = None;
            true
        }

        // 高风险命令阻止开关
        crate::autonomy_message::Message::AutonomyBlockHighRiskCommandsToggled(v) => {
            settings.block_high_risk_commands = v;
            settings.save_error = None;
            settings.save_error_translation = None;
            true
        }

        // Shell 重定向策略变更
        crate::autonomy_message::Message::AutonomyShellRedirectPolicyChanged(v) => {
            settings.shell_redirect_policy = v;
            settings.save_error = None;
            settings.save_error_translation = None;
            true
        }

        // 手动保存设置
        crate::autonomy_message::Message::AutonomySave => {
            settings.save_error = None;
            settings.save_error_translation = None;
            true
        }

        // 打开帮助模态框
        crate::autonomy_message::Message::AutonomyHelpOpen => {
            settings.show_help_modal = true;
            false
        }

        // 关闭帮助模态框
        crate::autonomy_message::Message::AutonomyHelpClose => {
            settings.show_help_modal = false;
            false
        }

        // 其他非自主性设置相关的消息，不做处理
        _ => false,
    }
}
