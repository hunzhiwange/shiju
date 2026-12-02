#[test]
#[cfg(not(any(target_os = "linux", windows)))]
fn acp_skill_mount_codex_accepts_native_contract() {
    assert!(super::super::validate("codex", true).is_ok());
    assert!(super::super::validate("codex", false).is_ok());
}

#[cfg(windows)]
#[test]
fn windows_codex_requires_review_before_enabling_skill_mounts() {
    assert!(super::super::validate("codex", false).is_ok());
    assert!(super::super::validate("codex", true).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_codex_keeps_unverified_host_mounts_and_model_source_gated() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
    };

    assert!(super::super::validate("codex", false).is_ok());
    assert!(super::super::validate("codex", true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(crate::acp::request::validate_linux_session_mcp("codex", source, false).is_ok());
        assert!(crate::acp::request::validate_linux_session_mcp("codex", source, true).is_err());
    }
    let launch_error = crate::acp::model_source::validate_linux_session_model_target("codex")
        .unwrap_err();
    assert_eq!(launch_error.to_string(), "codex: no verified Linux session_model launch");
    let capabilities = crate::acp::model_source::drivers::capabilities("codex");
    assert!(capabilities.iter().any(|entry| matches!(
        entry,
        AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal }
    )));
    assert!(capabilities.contains(&AcpModelSourceCapability::Unsupported {
        source: AcpModelSource::SessionModel,
        reason: AcpModelSourceRejectionReason::UnsupportedCli,
    }));
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_codex_uses_responses_for_both_bound_connection_shapes() {
    use crate::acp::model_source::drivers::source_protocol;
    use model_protocols::ModelProtocol;
    use model_types::ApiInfo;

    for (id, url) in [
        ("gpt-5.5", "https://api.example.invalid/v1/responses"),
        ("gpt-6.1-sol", "https://chatgpt.example.invalid/backend-api/codex/responses"),
    ] {
        let api = ApiInfo {
            id: id.into(),
            adapter: "openai-responses".into(),
            url: url.into(),
            protocols: None,
        };
        assert_eq!(source_protocol("codex", &api).unwrap(), ModelProtocol::Responses);
    }
}
