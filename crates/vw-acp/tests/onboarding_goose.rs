#[cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn windows_goose_installation_does_not_enable_stock_launches() {
    use acp_agent_registry::{
        builtin_agent_install_supported, builtin_agent_install_unavailable_reason,
        verify_windows_acp_launch, windows_acp_model_sources,
    };

    let install_blocker = if cfg!(target_arch = "x86_64") {
        None
    } else {
        Some("当前 Windows 架构暂无受审 ACP 托管制品")
    };
    assert_eq!(builtin_agent_install_supported("goose"), install_blocker.is_none());
    assert_eq!(
        builtin_agent_install_unavailable_reason("goose").as_deref(),
        install_blocker,
    );
    assert_eq!(windows_acp_model_sources("goose"), (false, false));

    let args = ["acp".to_owned()];
    for session_model in [false, true] {
        let error =
            verify_windows_acp_launch("goose", "goose.exe", &args, session_model).unwrap_err();
        assert_eq!(
            error,
            install_blocker.unwrap_or("Windows ACP has no reviewed launch for the selected model source"),
        );
    }
}
