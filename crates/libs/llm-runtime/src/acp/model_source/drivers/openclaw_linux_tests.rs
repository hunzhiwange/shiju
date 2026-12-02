use crate::acp::{model_source, request, skill_mounts};
use model_protocols::{ModelProtocol, ProtocolAuthentication};
use model_transport::routing_selection::{Execution, select_api};
use model_types::ApiInfo;
use provider_protocol_routes::RouteCapability::{Streaming, Text, Tools};
use provider_protocol_routes::RouteRejection;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource::{CliLocal, SessionModel},
    AcpModelSourceCapability::{Supported, Unsupported},
    AcpModelSourceRejectionReason::UnsupportedCli,
};

#[test]
fn acp_linux_openclaw_keeps_managed_capabilities_gated() {
    let sources = super::super::capabilities("openclaw");
    assert!(sources.contains(&Supported { source: CliLocal }));
    assert!(sources.contains(&Unsupported { source: SessionModel, reason: UnsupportedCli }));
    assert!(model_source::validate_linux_session_model_target("openclaw").is_err());

    assert!(skill_mounts::validate("openclaw", false).is_ok());
    assert!(skill_mounts::validate("openclaw", true).is_err());
    for source in [CliLocal, SessionModel] {
        assert!(request::validate_linux_session_mcp("openclaw", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("openclaw", source, true).is_err());
    }
}

#[test]
fn acp_linux_openclaw_bound_protocol_accepts_chat_and_rejects_responses() {
    let chat = ApiInfo {
        id: "fixture-openclaw-model".into(),
        url: "http://127.0.0.1:3210/v1".into(),
        adapter: "openai-compatible".into(),
        protocols: None,
    };
    let required = [Text, Streaming, Tools];
    let source = super::super::source_protocol("openclaw", &chat).unwrap();
    assert_eq!(source, ModelProtocol::Chat);
    let route =
        select_api(&chat, "openai-compatible", source, &required, &required, &[], Execution::Relay)
            .unwrap();
    assert_eq!(route.endpoint.protocol, ModelProtocol::Chat);
    assert_eq!(route.endpoint.url, "http://127.0.0.1:3210/v1/chat/completions");
    assert_eq!(route.endpoint.authentication, ProtocolAuthentication::Bearer {});

    let responses = ApiInfo {
        id: "gpt-6.1-sol".into(),
        url: "http://127.0.0.1:3210/backend-api/codex/responses".into(),
        adapter: "openai-responses".into(),
        protocols: None,
    };
    let source = super::super::source_protocol("openclaw", &responses).unwrap();
    assert_eq!(source, ModelProtocol::Chat);
    let error =
        select_api(&responses, "openai", source, &required, &required, &[], Execution::Relay)
            .unwrap_err();
    assert_eq!(error.reasons, [RouteRejection::ConversionUnavailable]);
}

#[test]
fn acp_linux_openclaw_native_tools_require_current_full_access() {
    let denied =
        acp_client::AcpClient::ensure_desktop_native_access("openclaw", false).unwrap_err();
    assert!(denied.to_string().contains("requires a current full access grant"));
    assert!(acp_client::AcpClient::ensure_desktop_native_access("openclaw", true).is_ok());
}
