use crate::acp::{model_source, request, skill_mounts};
use model_protocols::{ModelProtocol, ProtocolAuthentication};
use model_transport::routing_selection::{Execution, select_api};
use model_types::ApiInfo;
use provider_protocol_routes::RouteCapability::{Streaming, Text, Tools};
use provider_protocol_routes::RouteRejection;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_gemini_bound_protocol_accepts_gemini_and_rejects_responses() {
    let mut api = ApiInfo {
        id: "gemini-2.5-flash".into(),
        url: "http://127.0.0.1:3210/v1beta".into(),
        adapter: "google".into(),
        protocols: None,
    };
    let required = [Text, Streaming, Tools];
    let source = super::super::source_protocol("gemini", &api).unwrap();
    assert_eq!(source, ModelProtocol::Gemini);
    let route =
        select_api(&api, "google", source, &required, &required, &[], Execution::Relay).unwrap();
    assert_eq!(route.endpoint.protocol, ModelProtocol::Gemini);
    assert_eq!(
        route.endpoint.authentication,
        ProtocolAuthentication::ApiKeyHeader { name: "x-goog-api-key".into() }
    );

    api.id = "gpt-6.1-sol".into();
    api.url = "http://127.0.0.1:3210/v1".into();
    api.adapter = "openai-responses".into();
    let source = super::super::source_protocol("gemini", &api).unwrap();
    assert_eq!(source, ModelProtocol::Gemini);
    let error =
        select_api(&api, "openai", source, &required, &required, &[], Execution::Relay).unwrap_err();
    assert_eq!(error.reasons, [RouteRejection::ConversionUnavailable]);
}

#[test]
fn acp_linux_gemini_production_capabilities_keep_candidate_gated() {
    let capabilities = super::super::capabilities("gemini");
    assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(capabilities.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    let error = model_source::validate_linux_session_model_target("gemini").unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
    assert!(skill_mounts::validate("gemini", false).is_ok());
    assert!(skill_mounts::validate("gemini", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("gemini", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("gemini", source, true).is_err());
    }
}
