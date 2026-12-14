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
