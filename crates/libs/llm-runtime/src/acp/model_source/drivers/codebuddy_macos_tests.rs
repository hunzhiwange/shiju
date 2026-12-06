use model_protocols::ModelProtocol;
use model_types::ApiInfo;

#[test]
fn acp_macos_codebuddy_uses_chat_for_both_upstream_adapters() {
    for adapter in ["openai-compatible", "openai-responses"] {
        let api = ApiInfo {
            id: "codebuddy-fixture".into(),
            url: "http://127.0.0.1:1/v1".into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("codebuddy", &api).unwrap(),
            ModelProtocol::Chat
        );
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn acp_macos_codebuddy_intel_only_publishes_cli_local() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    assert_eq!(
        super::super::capabilities("codebuddy"),
        vec![
            Capability::Unsupported { source: Source::SessionModel, reason: Reason::UnsupportedCli },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
}

#[test]
fn acp_model_source_codebuddy_uses_subscription_sampling_only_on_the_bound_route() {
    use super::{configure, AcpLaunchProfile};
    use agent_config::schema::AcpAgentConfig;

    let config = AcpAgentConfig {
        command: "codebuddy".into(),
        args: vec!["--acp".into()],
        ..Default::default()
    };
    let endpoint = "http://127.0.0.1:12345";
    for (bound, url, accepted) in [
        (true, "https://api.openai.com/v1", cfg!(all(target_os = "macos", target_arch = "aarch64"))),
        (false, "https://api.openai.com/v1", false),
        (true, "https://example.invalid/v1", false),
    ] {
        let identity = model_transport::RelayIdentity {
            tenant: vw_api_transport::TenantScope::default(),
            project: "codebuddy-test".into(),
            session: "isolated:codebuddy".into(),
            provider: "openai".into(),
            model: "gpt-6.2-sol".into(),
            generation: 0,
        };
        let mut launch = AcpLaunchProfile::new(&config, identity).unwrap();
        launch.model_has_connection = bound;
        launch.model_supports_tool_call = true;
        launch.model_api = Some(ApiInfo {
            id: "gpt-6.2-sol".into(),
            url: url.into(),
            adapter: "openai-responses".into(),
            protocols: None,
        });
        assert_eq!(configure(&mut launch, endpoint).is_ok(), accepted, "{bound} {url}");
    }
}
