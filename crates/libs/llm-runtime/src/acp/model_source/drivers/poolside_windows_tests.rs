use super::super::{capabilities, source_protocol};
use super::{AcpLaunchProfile, configure};
use crate::acp::source_selection::validate_source_capability;
use model_protocols::{ModelProtocol, ProtocolAuthentication};
use model_transport::routing_selection::{Execution, select_api};
use model_types::ApiInfo;
use provider_protocol_routes::{
    RouteCapability::{Streaming, Text, Tools},
    RouteRejection,
};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_poolside_installation_keeps_model_sources_closed_until_isolation_is_reviewed() {
    let agent = "poolside";
    let unavailable = "Windows ACP has no reviewed launch for the selected model source";
    assert!(acp_agent_registry::builtin_agent_install_supported(agent));
    let terms = acp_agent_registry::builtin_agent_install_terms(agent).unwrap();
    assert_eq!(terms.version, "1.0.16");
    assert_eq!(terms.agent, agent);

    let available = capabilities(agent);
    assert_eq!(acp_agent_registry::windows_acp_model_sources(agent), (false, false));
    let args = ["acp".into()];
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(available.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
        assert_eq!(validate_source_capability(&available, source), Err(Reason::UnsupportedCli));
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch(agent, "pool.exe", &args, session_model)
                .unwrap_err(),
            unavailable
        );
    }
}

#[test]
fn windows_poolside_bound_protocol_accepts_chat_and_rejects_responses() {
    let chat = ApiInfo {
        id: "poolside-chat-fixture".into(),
        adapter: "openai-compatible".into(),
        url: "http://127.0.0.1:3210/v1".into(),
        protocols: None,
    };
    let required = [Text, Streaming, Tools];
    let source = source_protocol("poolside", &chat).unwrap();
    assert_eq!(source, ModelProtocol::Chat);
    let route =
        select_api(&chat, "openai-compatible", source, &required, &required, &[], Execution::Relay)
            .unwrap();
    assert_eq!(route.endpoint.protocol, ModelProtocol::Chat);
    assert_eq!(route.endpoint.url, "http://127.0.0.1:3210/v1/chat/completions");
    assert_eq!(route.endpoint.authentication, ProtocolAuthentication::Bearer {});

    let responses = ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai-responses".into(),
        url: "http://127.0.0.1:3210/backend-api/codex/responses".into(),
        protocols: None,
    };
    let source = source_protocol("poolside", &responses).unwrap();
    assert_eq!(source, ModelProtocol::Chat);
    let rejection =
        select_api(&responses, "openai", source, &required, &required, &[], Execution::Relay)
            .unwrap_err();
    assert_eq!(rejection.reasons, [RouteRejection::ConversionUnavailable]);
}

#[test]
fn windows_poolside_rejects_unreviewed_launch_before_injecting_relay_configuration() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "pool.exe".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:poolside".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    let error = AcpLaunchProfile::new_for_agent("poolside", &config, identity.clone())
        .err()
        .expect("Poolside must not borrow another adapter's private launch directory");
    assert_eq!(
        error.to_string(),
        "private ACP launch directory ACL verification unavailable for this adapter"
    );
    // GLM is the only Windows profile constructor using the private DACL path today.
    let mut profile = AcpLaunchProfile::new_for_agent("glm-acp-agent", &config, identity).unwrap();
    let original_env = profile.config().env.clone();
    let directory = profile.directory().to_path_buf();
    let original_files = std::fs::read_dir(&directory).unwrap().count();
    let error = configure(&mut profile, "http://127.0.0.1:12345/").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Poolside session_model requires a reviewed Windows Docker and host isolation launcher"
    );
    assert_eq!(profile.config().env, original_env);
    assert_eq!(profile.config().command, config.command);
    assert_eq!(profile.config().args, config.args);
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), original_files);
    assert!(profile.session_model_id.is_none());
    drop(profile);
    assert!(!directory.exists());
}
