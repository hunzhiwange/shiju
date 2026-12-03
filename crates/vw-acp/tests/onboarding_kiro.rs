#[cfg(windows)]
#[tokio::test]
async fn windows_kiro_installer_does_not_enable_login_or_model_selection() {
    use acp_agent_registry::{
        builtin_agent_install_supported, manual_install_commands, verify_windows_acp_launch,
        windows_acp_model_sources,
    };

    assert!(manual_install_commands("kiro").is_empty());
    assert_eq!(windows_acp_model_sources("kiro"), (false, false));
    let x64 = cfg!(target_arch = "x86_64");
    assert_eq!(builtin_agent_install_supported("kiro"), x64);
    let reason = if x64 {
        "Windows ACP has no reviewed launch for the selected model source"
    } else {
        "当前 Windows 架构暂无受审 ACP 托管制品"
    };
    let args = ["acp", "--agent-engine", "v3", "--auth-method", "cli"].map(str::to_owned);
    for session_model in [false, true] {
        let error =
            verify_windows_acp_launch("kiro", r"C:\Kiro-Cli\kiro-cli.exe", &args, session_model)
                .unwrap_err();
        assert_eq!(error, reason);
    }
    #[cfg(target_arch = "aarch64")]
    {
        let spec = vw_acp::resolve_agent_spec("kiro").unwrap();
        assert!(spec.command.is_empty() && spec.args.is_empty());
        assert_eq!(acp_agent_registry::install_builtin_agent("kiro").await.unwrap_err(), reason);
    }
}
