use super::{AcpLaunchProfile, configure};
use agent_config::schema::AcpAgentConfig;
use model_protocols::ModelProtocol;
use model_transport::RelayIdentity;

#[test]
fn iflow_macos_client_protocol_stays_chat_for_responses_models() {
    let api = serde_json::from_value(serde_json::json!({
        "id": "gpt-6.1-sol",
        "adapter": "openai-responses",
        "url": "https://example.invalid/v1/responses"
    }))
    .unwrap();
    assert_eq!(super::super::source_protocol("iflow", &api).unwrap(), ModelProtocol::Chat);
}

#[test]
fn iflow_macos_launch_rejects_unpinned_arguments_and_unowned_relay() {
    let mut profile = AcpLaunchProfile::new(
        &AcpAgentConfig {
            command: "iflow".into(),
            args: vec!["--experimental-acp".into(), "--resume".into()],
            ..Default::default()
        },
        RelayIdentity {
            tenant: Default::default(),
            project: "iflow-macos-test".into(),
            session: "iflow-macos-launch-test".into(),
            provider: "fixture".into(),
            model: "deepseek-v4.1-flash-1017".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.model_supports_temperature = true;
    let error = configure(&mut profile, "http://127.0.0.1:12345", false).unwrap_err();
    assert!(error.to_string().contains("pinned ACP argument list"));

    let mut config = profile.config().clone();
    config.env.clear();
    config.args.pop();
    let mut profile = AcpLaunchProfile::new(&config, profile.binding.identity().clone()).unwrap();
    profile.model_supports_temperature = true;
    for endpoint in [
        "http://example.invalid:12345",
        "http://127.0.0.1:12345/v1",
        "http://user@127.0.0.1:12345",
    ] {
        let error = configure(&mut profile, endpoint, false).unwrap_err();
        assert!(error.to_string().contains("owned loopback"));
        assert!(!profile.config().env.contains_key("IFLOW_apiKey"));
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn iflow_macos_intel_keeps_managed_models_gated() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    assert_eq!(
        super::super::capabilities("iflow"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
}
