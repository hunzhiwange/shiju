use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_vibe_does_not_advertise_candidate_model_binding() {
    let capabilities = super::super::capabilities("vibe");
    assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(capabilities.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    let error = model_source::validate_linux_session_model_target("vibe").unwrap_err();
    assert_eq!(error.to_string(), "vibe: no verified Linux session_model launch");
}

#[test]
fn acp_linux_vibe_candidate_protocol_depends_on_the_selected_model() {
    use model_protocols::ModelProtocol::{Chat, Messages, Responses};

    for (adapter, path, protocol) in [
        ("openai-compatible", "/v1", Chat),
        ("openai", "/v1/responses/", Responses),
        ("openai-responses", "/v1", Responses),
        ("anthropic", "/v1", Messages),
        ("google", "/v1beta", Chat),
    ] {
        let api = model_types::ApiInfo {
            protocols: None,
            id: "fixture".into(),
            url: format!("https://example.invalid{path}"),
            adapter: adapter.into(),
        };
        assert_eq!(super::super::source_protocol("vibe", &api).unwrap(), protocol, "{adapter}");
    }
}

#[test]
fn acp_linux_vibe_requires_verified_session_mounts() {
    assert!(skill_mounts::validate("vibe", false).is_ok());
    assert!(skill_mounts::validate("vibe", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("vibe", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("vibe", source, true).is_err());
    }
}
