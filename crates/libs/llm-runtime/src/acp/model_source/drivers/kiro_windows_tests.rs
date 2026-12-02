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
fn windows_kiro_routes_tool_capable_models_to_native_responses() {
    let api = ApiInfo {
        id: "kiro-bound-fixture".into(),
        adapter: "openai-responses".into(),
        url: "http://127.0.0.1:3210/v1".into(),
        protocols: None,
    };
    let source = source_protocol("kiro", &api).unwrap();
    assert_eq!(source, ModelProtocol::Responses);

    let required = [Text, Streaming, Tools];
    let route = select_api(&api, "openai", source, &required, &required, &[], Execution::Relay)
        .unwrap();
    assert_eq!(route.endpoint.protocol, ModelProtocol::Responses);
    assert_eq!(route.endpoint.url, "http://127.0.0.1:3210/v1/responses");
    assert_eq!(route.endpoint.authentication, ProtocolAuthentication::Bearer {});
    assert_eq!(route.binding.model, api.id);
    assert!(!route.conversion_required);

    let error =
        select_api(&api, "openai", source, &required, &[Text, Streaming], &[], Execution::Relay)
            .unwrap_err();
    assert_eq!(error.reasons, [RouteRejection::CapabilityUnavailable]);
}

#[test]
fn windows_kiro_keeps_both_model_sources_gated() {
    let advertised = capabilities("kiro");
    for source in [Source::SessionModel, Source::CliLocal] {
        assert!(advertised.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
    }
}
