use super::super::{capabilities, source_protocol};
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
fn windows_gemini_bound_route_requires_the_native_protocol() {
    let gemini = ApiInfo {
        id: "gemini-2.5-flash".into(),
        adapter: "google".into(),
        url: "http://127.0.0.1:3210/v1beta".into(),
        protocols: None,
    };
    let required = [Text, Streaming, Tools];
    let source = source_protocol("gemini", &gemini).unwrap();
    assert_eq!(source, ModelProtocol::Gemini);
    let route =
        select_api(&gemini, "google", source, &required, &required, &[], Execution::Relay)
            .unwrap();
    assert_eq!(route.endpoint.protocol, ModelProtocol::Gemini);
    assert_eq!(
        route.endpoint.authentication,
        ProtocolAuthentication::ApiKeyHeader { name: "x-goog-api-key".into() }
    );

    let responses = ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai-responses".into(),
        url: "http://127.0.0.1:3210/v1".into(),
        protocols: None,
    };
    let source = source_protocol("gemini", &responses).unwrap();
    assert_eq!(source, ModelProtocol::Gemini);
    let error =
        select_api(&responses, "openai", source, &required, &required, &[], Execution::Relay)
            .unwrap_err();
    assert_eq!(error.reasons, [RouteRejection::ConversionUnavailable]);
}

#[test]
fn windows_gemini_retains_the_reviewed_artifact_gate_for_both_sources() {
    let advertised = capabilities("gemini");
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            advertised.contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        let error = acp_agent_registry::verify_windows_acp_launch(
            "gemini",
            "node.exe",
            &["bundle/gemini.js".into(), "--experimental-acp".into()],
            session_model,
        )
        .unwrap_err();
        assert_eq!(error, "Windows ACP has no reviewed launch for the selected model source");
    }
}
