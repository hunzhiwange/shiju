use model_protocols::ModelProtocol;
use model_types::ApiInfo;

#[test]
fn acp_macos_grok_keeps_chat_as_the_client_protocol() {
    for adapter in ["openai-compatible", "openai-responses"] {
        let api = ApiInfo {
            id: "grok-fixture".into(),
            url: "http://127.0.0.1:1/v1".into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("grok", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[cfg(target_arch = "aarch64")]
#[test]
fn acp_macos_grok_rejects_unreviewed_native_and_fallback_entries() {
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    let binary = root.path().join("grok");
    std::fs::write(&binary, b"synthetic executable with the expected name").unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let verify = |command| acp_agent_registry::verify_bound_model_executable("grok", command);
    assert!(verify(binary.to_str().unwrap()).unwrap_err().contains("reviewed native 1.0.77"));
    assert!(verify("npx").unwrap_err().contains("absolute"));
}

#[cfg(target_arch = "x86_64")]
#[test]
fn acp_macos_grok_intel_keeps_bound_model_launch_gated() {
    use crate::acp::source_selection::validate_source_capability;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceRejectionReason as Reason,
    };

    let capabilities = super::super::capabilities("grok");
    assert_eq!(
        validate_source_capability(&capabilities, Source::SessionModel),
        Err(Reason::UnsupportedCli)
    );
    assert_eq!(validate_source_capability(&capabilities, Source::CliLocal), Ok(()));
    let error = acp_agent_registry::verify_bound_model_executable("grok", "/usr/bin/true")
        .unwrap_err();
    assert!(error.contains("Darwin arm64"));
}
