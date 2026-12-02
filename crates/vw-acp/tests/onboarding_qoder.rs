#[cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn windows_qoder_install_does_not_advertise_unverified_launches() {
    use acp_agent_registry::{
        builtin_agent_install_supported, verify_windows_acp_launch, windows_acp_model_sources,
    };

    assert!(builtin_agent_install_supported("qoder"));
    assert_eq!(windows_acp_model_sources("qoder"), (false, false));
    let rejected_launches = [
        ("qodercli.exe", vec!["--acp".into()]),
        ("npx", vec!["@qoder-ai/qodercli@latest".into(), "--acp".into()]),
    ];
    for (command, args) in rejected_launches {
        for session_model in [false, true] {
            let error =
                verify_windows_acp_launch("qoder", command, &args, session_model).unwrap_err();
            assert_eq!(error, "Windows ACP has no reviewed launch for the selected model source");
        }
    }
}
