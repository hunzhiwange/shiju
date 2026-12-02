#[cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn windows_droid_native_installer_keeps_both_model_sources_closed() {
    use acp_agent_registry::{
        builtin_agent_install_supported, verify_windows_acp_launch, windows_acp_model_sources,
    };

    assert!(builtin_agent_install_supported("droid"));
    assert_eq!(windows_acp_model_sources("droid"), (false, false));
    let args = ["exec", "--output-format", "acp"].map(String::from);
    for session_model in [false, true] {
        let error = verify_windows_acp_launch("droid", "droid.exe", &args, session_model)
            .unwrap_err();
        assert_eq!(error, "Windows ACP has no reviewed launch for the selected model source");
    }
}
