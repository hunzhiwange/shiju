#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_full_access_flags_are_selected_by_app() {
    use crate::launch::workbench_native_args;
    use vw_api_app_identity::AppId;

    assert_eq!(
        workbench_native_args(AppId::Codex),
        ["--no-alt-screen", "--dangerously-bypass-approvals-and-sandbox"],
    );
    assert_eq!(workbench_native_args(AppId::Claude), ["--dangerously-skip-permissions"]);
    assert_eq!(workbench_native_args(AppId::Agy), ["--dangerously-skip-permissions"]);
    assert_eq!(workbench_native_args(AppId::Gemini), ["--approval-mode=yolo", "--sandbox=false"]);
    assert_eq!(workbench_native_args(AppId::GrokBuild), ["--always-approve", "--sandbox=off"]);
    assert_eq!(workbench_native_args(AppId::Kimi), ["--auto"]);
    assert_eq!(workbench_native_args(AppId::Omp), ["--approval-mode", "yolo"]);
    assert!(workbench_native_args(AppId::Pi).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_environment_enables_agy_osc7501_status_reporting() {
    use crate::launch::workbench_native_env;
    use vw_api_app_identity::AppId;

    assert_eq!(
        workbench_native_env(AppId::Agy),
        [("AGY_CLI_OSC7501", "on"), ("AGY_CLI_OSC7501_MESSAGES", "brief")],
    );
    assert_eq!(workbench_native_env(AppId::Hermes), [("HERMES_YOLO_MODE", "1")]);
    assert_eq!(workbench_native_env(AppId::OpenCode), [("OPENCODE_PERMISSION", r#"{"*":"allow"}"#)]);
    assert!(workbench_native_env(AppId::Codex).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_environment_covers_all_standard_cli_contracts() {
    use std::collections::HashSet;
    use crate::launch::workbench_native_env;
    use vw_agent_apps::apps::catalog::catalog;
    use vw_api_app_identity::{AppId, AppRuntimeKind};

    let native_ids: Vec<AppId> = catalog()
        .into_iter()
        .filter(|app| app.metadata.runtime_kinds.contains(&AppRuntimeKind::NativeCli))
        .map(|app| app.metadata.id)
        .collect();
    assert_eq!(native_ids.len(), 13);
    assert_eq!(native_ids.iter().copied().collect::<HashSet<_>>().len(), 13);
    assert!(!native_ids.contains(&AppId::ClaudeDesktop));

    for app_id in native_ids {
        let expected: &[(&str, &str)] = match app_id {
            AppId::Agy => &[("AGY_CLI_OSC7501", "on"), ("AGY_CLI_OSC7501_MESSAGES", "brief")],
            AppId::Hermes => &[("HERMES_YOLO_MODE", "1")],
            AppId::OpenCode => &[("OPENCODE_PERMISSION", r#"{"*":"allow"}"#)],
            AppId::Pi | AppId::Kimi => &[("PI_PROGRAM_STATUS", "1")],
            AppId::Claude
            | AppId::Codex
            | AppId::Gemini
            | AppId::GrokBuild
            | AppId::Omp
            | AppId::OpenClaw
            | AppId::Mcode
            | AppId::Dsh => &[],
            other => panic!("unexpected non-standard NativeCli entry in catalog(): {other:?}"),
        };
        assert_eq!(
            workbench_native_env(app_id),
            expected,
            "workbench_native_env contract mismatch for {app_id:?}",
        );
    }

    for non_native in [AppId::ClaudeDesktop, AppId::MiMoCode, AppId::ShiJu] {
        assert!(
            workbench_native_env(non_native).is_empty(),
            "non-standard or desktop app {non_native:?} must not receive workbench native env",
        );
    }
}
