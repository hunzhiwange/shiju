use super::*;

use desktop_settings_security::app_init::state::{AutonomyListKind, AutonomySettingsTab};
use config_security::{
    AutonomyLevel, ShellRedirectPolicy,
};

fn app() -> AutonomySettingsState { AutonomySettingsState::default() }

fn apply(app: &mut AutonomySettingsState, message: crate::autonomy_message::Message) {
    let _ = update(app, message);
}

#[test]
fn update_tracks_field_changes_and_help_modal() {
    let mut app = app();
    app.save_error = Some("old".to_string());

    let _ = update(&mut app, crate::autonomy_message::Message::AutonomyLevelChanged(AutonomyLevel::Full));
    let _ = update(&mut app, crate::autonomy_message::Message::AutonomyWorkspaceOnlyToggled(true));
    let _ = update(
        &mut app,
        crate::autonomy_message::Message::AutonomyShellRedirectPolicyChanged(ShellRedirectPolicy::Strip),
    );
    assert_eq!(app.level, AutonomyLevel::Full);
    assert!(app.workspace_only);
    assert_eq!(app.shell_redirect_policy, ShellRedirectPolicy::Strip);
    assert!(app.save_error.is_none());

    let _ = update(&mut app, crate::autonomy_message::Message::AutonomyHelpOpen);
    assert!(app.show_help_modal);
    let _ = update(&mut app, crate::autonomy_message::Message::AutonomyHelpClose);
    assert!(!app.show_help_modal);
}

#[test]
fn update_tracks_risk_field_changes() {
    let mut app = app();
    app.save_error = Some("old".to_string());

    apply(&mut app, crate::autonomy_message::Message::AutonomyRequireApprovalForMediumRiskToggled(false));
    apply(&mut app, crate::autonomy_message::Message::AutonomyBlockHighRiskCommandsToggled(false));
    assert!(!app.require_approval_for_medium_risk);
    assert!(!app.block_high_risk_commands);
    assert!(app.save_error.is_none());
}

fn list_snapshots(app: &AutonomySettingsState) -> [Vec<String>; 6] {
    [AutonomyListKind::AllowedCommands, AutonomyListKind::ForbiddenPaths, AutonomyListKind::ShellEnvPassthrough, AutonomyListKind::AutoApprove, AutonomyListKind::AlwaysAsk, AutonomyListKind::AllowedRoots].map(|kind| app.list(kind).to_vec())
}

#[test]
fn each_autonomy_list_adds_trimmed_values_and_removes_by_index_in_isolation() {
    let cases = [
        (AutonomyListKind::AllowedCommands, "  cargo test  "),
        (AutonomyListKind::ForbiddenPaths, "  /工作区/私密  "),
        (AutonomyListKind::ShellEnvPassthrough, "  RUST_LOG  "),
        (AutonomyListKind::AutoApprove, "  file_read  "),
        (AutonomyListKind::AlwaysAsk, "  shell  "),
        (AutonomyListKind::AllowedRoots, "  /tmp/safe  "),
    ];

    for (kind, input) in cases {
        let mut app = app();
        for list_kind in [AutonomyListKind::AllowedCommands, AutonomyListKind::ForbiddenPaths, AutonomyListKind::ShellEnvPassthrough, AutonomyListKind::AutoApprove, AutonomyListKind::AlwaysAsk, AutonomyListKind::AllowedRoots] {
            app.list_mut(list_kind).clear();
        }
        let before = list_snapshots(&app);

        apply(&mut app, crate::autonomy_message::Message::AutonomyListDraftChanged(kind, input.to_string()));
        apply(&mut app, crate::autonomy_message::Message::AutonomyListAdd(kind));

        let after_add = list_snapshots(&app);
        assert_eq!(app.list(kind), &[input.trim().to_string()]);
        for other in [AutonomyListKind::AllowedCommands, AutonomyListKind::ForbiddenPaths, AutonomyListKind::ShellEnvPassthrough, AutonomyListKind::AutoApprove, AutonomyListKind::AlwaysAsk, AutonomyListKind::AllowedRoots] {
            if other != kind {
                assert_eq!(after_add[other.index()], before[other.index()]);
            }
        }
        assert!(app.list_editor.draft(kind).is_empty());

        apply(&mut app, crate::autonomy_message::Message::AutonomyListRemoveConfirmed(kind, 0));
        assert_eq!(app.list(kind).len(), 1);

        apply(&mut app, crate::autonomy_message::Message::AutonomyListRemoveRequested(kind, 0));
        assert!(app.list_editor.is_remove_pending(kind, 0));
        assert_eq!(app.list(kind).len(), 1);
        apply(&mut app, crate::autonomy_message::Message::AutonomyListRemoveCanceled);
        assert!(!app.list_editor.is_remove_pending(kind, 0));

        apply(&mut app, crate::autonomy_message::Message::AutonomyListRemoveRequested(kind, 0));
        apply(&mut app, crate::autonomy_message::Message::AutonomyListRemoveConfirmed(kind, 0));
        assert!(app.list(kind).is_empty());
    }
}

#[test]
fn autonomy_list_add_rejects_blank_duplicate_and_invalid_environment_names() {
    use crate::autonomy_message::Message;

    let mut app = app();
    app.allowed_commands = vec!["cargo".to_string()];
    let commands = AutonomyListKind::AllowedCommands;
    let environment = AutonomyListKind::ShellEnvPassthrough;

    for (input, error) in [(" ", "列表项不能为空"), (" cargo ", "该列表项已存在")] {
        apply(&mut app, Message::AutonomyListDraftChanged(commands, input.into()));
        assert_eq!(app.list_editor.error(commands), None);
        assert!(!update(&mut app, Message::AutonomyListAdd(commands)));
        assert_eq!(app.allowed_commands, ["cargo"]);
        assert_eq!(app.list_editor.error(commands), Some(error));
    }

    app.save_error = Some("save failed".into());
    for invalid in ["1PATH", "BAD-NAME", "中文变量"] {
        apply(&mut app, Message::AutonomyListDraftChanged(environment, invalid.into()));
        assert!(!update(&mut app, Message::AutonomyListAdd(environment)));
        assert!(app.shell_env_passthrough.is_empty());
        assert_eq!(
            app.list_editor.error(environment),
            Some("环境变量名必须匹配 [A-Za-z_][A-Za-z0-9_]*"),
        );
        assert_eq!(app.list_editor.error(commands), Some("该列表项已存在"));
        assert_eq!(app.save_error.as_deref(), Some("save failed"));
    }

    apply(&mut app, Message::AutonomyListDraftChanged(environment, "RUST_LOG".into()));
    assert_eq!(app.list_editor.error(environment), None);
    assert_eq!(app.list_editor.error(commands), Some("该列表项已存在"));
}

#[test]
fn command_suggestions_add_without_replacing_the_input() {
    use crate::autonomy_message::Message;

    let mut app = app();
    let kind = AutonomyListKind::AllowedCommands;
    app.allowed_commands.clear();
    assert!(!update(&mut app, Message::AutonomyListDraftChanged(kind, "g".into())));
    assert_eq!(app.list_editor.suggestions_open, Some(kind));

    for command in ["git", "grep"] {
        assert!(update(&mut app, Message::AutonomySuggestedItemAdded(kind, command.into())));
    }
    assert!(!update(&mut app, Message::AutonomySuggestedItemAdded(kind, "git".into())));
    assert_eq!(app.allowed_commands, ["git", "grep"]);
    assert_eq!(app.list_editor.draft(kind), "g");

    assert!(!update(&mut app, Message::AutonomyListSuggestionsToggled(kind)));
    assert_eq!(app.list_editor.suggestions_open, None);
}

#[test]
fn structured_lists_are_cloned_directly_into_persisted_autonomy_config() {
    let mut app = app();
    app.allowed_commands = vec!["cargo test --workspace".to_string()];
    app.forbidden_paths = vec!["/私密 目录".to_string()];
    app.shell_env_passthrough = vec!["RUST_LOG".to_string()];
    app.auto_approve = vec!["file_read".to_string()];
    app.always_ask = vec!["shell".to_string()];
    app.allowed_roots = vec!["/工作区".to_string()];
    let mut config = config_security::AutonomyConfig::default();

    apply_autonomy_settings_to_config(&app, &mut config);

    for kind in [AutonomyListKind::AllowedCommands, AutonomyListKind::ForbiddenPaths, AutonomyListKind::ShellEnvPassthrough, AutonomyListKind::AutoApprove, AutonomyListKind::AlwaysAsk, AutonomyListKind::AllowedRoots] {
        assert_eq!(config_list(&config, kind), app.list(kind));
    }
}

#[test]
fn update_save_clears_error() {
    let mut app = app();

    app.save_error = Some("retry".to_string());
    apply(&mut app, crate::autonomy_message::Message::AutonomySave);
    assert!(app.save_error.is_none());
}

#[test]
fn update_reselects_permissions_without_persisting() {
    let mut app = app();
    app.save_error = Some("keep".to_string());

    apply(&mut app, crate::autonomy_message::Message::AutonomyTabSelected(AutonomySettingsTab::Permissions));

    assert_eq!(app.active_tab, AutonomySettingsTab::Permissions);
    assert_eq!(app.save_error.as_deref(), Some("keep"));
}

#[test]
fn update_ignores_non_autonomy_messages() {
    let mut app = app();
    app.save_error = Some("unchanged".to_string());
    let before = app.clone();

    apply(&mut app, crate::autonomy_message::Message::None);

    assert_eq!(app.level, before.level);
    assert_eq!(app.workspace_only, before.workspace_only);
    assert_eq!(app.save_error, before.save_error);
    assert_eq!(app.show_help_modal, before.show_help_modal);
}

#[test]
fn tool_approval_preserves_overlapping_rules_until_edited() {
    use crate::autonomy_message::Message::{AutonomyToolApprovalChanged, AutonomyToolQueryChanged};
    use desktop_settings_security::app_init::state::ToolApproval;
    let mut state = app();
    state.auto_approve = vec!["read".into(), "x".into()];
    state.always_ask = vec!["x".into(), "write".into()];
    assert!(!update(&mut state, AutonomyToolQueryChanged("x".into())));
    assert_eq!(state.tool_approval("x"), ToolApproval::AlwaysAsk);
    let change = |approval| AutonomyToolApprovalChanged("x".into(), approval);
    assert!(!update(&mut state, change(ToolApproval::AlwaysAsk)));
    assert_eq!(state.auto_approve, ["read", "x"]);
    assert!(update(&mut state, change(ToolApproval::AutoApprove)));
    assert_eq!(state.always_ask, ["write"]);
    assert_eq!(state.auto_approve, ["read", "x"]);
    assert!(update(&mut state, change(ToolApproval::Default)));
    assert_eq!(state.auto_approve, ["read"]);
    assert_eq!(state.always_ask, ["write"]);
}
