use super::{AcpLaunchProfile, configure};
#[cfg(target_arch = "x86_64")]
use crate::acp::source_selection::validate_source_capability;
use agent_config::schema::AcpAgentConfig;
use model_protocols::ModelProtocol;
use model_transport::RelayIdentity;
use std::path::Path;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

const RELAY: &str = "http://127.0.0.1:12345/";

#[test]
fn acp_macos_amp_acp_keeps_messages_and_reviewed_source_gates() {
    let responses = model_types::ApiInfo {
        id: "fixture".into(),
        adapter: "openai-responses".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("amp-acp", &responses).unwrap(),
        ModelProtocol::Messages
    );

    let capabilities = super::super::capabilities("amp-acp");
    let unsupported = |source| AcpModelSourceCapability::Unsupported {
        source,
        reason: AcpModelSourceRejectionReason::UnsupportedCli,
    };
    assert!(capabilities.contains(&unsupported(AcpModelSource::CliLocal)));
    #[cfg(target_arch = "x86_64")]
    for source in [AcpModelSource::SessionModel, AcpModelSource::CliLocal] {
        assert_eq!(
            validate_source_capability(&capabilities, source),
            Err(AcpModelSourceRejectionReason::UnsupportedCli)
        );
    }
    #[cfg(target_arch = "aarch64")]
    assert_eq!(
        capabilities.contains(&AcpModelSourceCapability::Supported {
            source: AcpModelSource::SessionModel,
        }),
        acp_agent_registry::reviewed_agent_command("amp-acp")
            .is_ok_and(|command| command.is_some()),
    );
}

fn profile(args: Vec<String>) -> AcpLaunchProfile {
    let config = AcpAgentConfig { args, ..Default::default() };
    AcpLaunchProfile::new(
        &config,
        RelayIdentity {
            tenant: Default::default(),
            project: "amp-macos-test".into(),
            session: "session:amp-acp".into(),
            provider: "fixture".into(),
            model: "amp-messages-fixture".into(),
            generation: 0,
        },
    )
    .unwrap()
}

#[test]
fn acp_macos_amp_acp_binds_only_the_private_relay_and_exact_model() {
    let mut profile = profile(Vec::new());
    profile.model_supports_tool_call = true;
    configure(&mut profile, RELAY).unwrap();

    let env = &profile.config().env;
    assert_eq!(env["SHIJU_AMP_RELAY_URL"], RELAY);
    assert_eq!(env["SHIJU_AMP_MODEL"], "amp-messages-fixture");
    assert!(env["SHIJU_AMP_RELAY_TOKEN"] == profile.binding.bearer_token());
    assert!(!env.contains_key("ANTHROPIC_API_KEY"));
    let state = Path::new(&env["AMP_ACP_STATE_DIR"]);
    assert!(state.starts_with(profile.directory().join("acp-amp-state")) && state.is_dir());
}

#[test]
fn acp_macos_amp_acp_rejects_invalid_launch_before_creating_state() {
    for (args, endpoint, tools, message) in [
        (vec!["--custom".into()], RELAY, true, "Amp custom launch arguments are not verified"),
        (
            Vec::new(),
            "http://127.0.0.1:12345/v1/messages",
            true,
            "Amp requires a private loopback relay",
        ),
        (Vec::new(), RELAY, false, "Amp requires a selected tool-capable model"),
    ] {
        let mut profile = profile(args);
        profile.model_supports_tool_call = tools;
        let error = configure(&mut profile, endpoint).unwrap_err();
        assert_eq!(error.to_string(), message);
        assert!(!profile.directory().join("acp-amp-state").exists());
        assert!(!profile.config().env.contains_key("SHIJU_AMP_RELAY_TOKEN"));
    }
}
