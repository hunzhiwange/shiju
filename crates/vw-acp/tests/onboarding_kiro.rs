#[cfg(windows)]
#[tokio::test]
async fn windows_kiro_keeps_unreviewed_installer_and_launches_unavailable() {
    use acp_agent_registry::{
        builtin_agent_install_supported, install_builtin_agent, manual_install_commands,
        verify_windows_acp_launch, windows_acp_model_sources,
    };

    let spec = vw_acp::resolve_agent_spec("kiro").expect("Kiro must remain registered");
    assert!(spec.command.is_empty() && spec.args.is_empty());
    assert!(!builtin_agent_install_supported("kiro"));
    assert!(manual_install_commands("kiro").is_empty());
    assert_eq!(windows_acp_model_sources("kiro"), (false, false));
    let reason = "当前 Windows 架构暂无受审 ACP 托管制品";
    assert_eq!(install_builtin_agent("kiro").await.unwrap_err(), reason);

    let args = ["acp", "--agent-engine", "v3", "--auth-method", "cli"].map(str::to_owned);
    for session_model in [false, true] {
        let error = verify_windows_acp_launch(
            "kiro",
            r"C:\Kiro-Cli\kiro-cli.exe",
            &args,
            session_model,
        )
        .unwrap_err();
        assert_eq!(error, reason);
    }
}
