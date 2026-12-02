use super::{AcpLaunchProfile, configure};
use model_protocols::ModelProtocol;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

#[test]
fn junie_macos_uses_chat_for_the_reviewed_custom_model_profile() {
    let responses = model_types::ApiInfo {
        id: "fixture".into(),
        adapter: "openai-responses".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(super::super::source_protocol("junie", &responses).unwrap(), ModelProtocol::Chat);
    assert_eq!(super::super::verified_release("junie"), Some("26.11.2 (4100.5)"));
}

#[test]
fn junie_macos_keeps_the_stock_source_unavailable() {
    let capabilities = super::super::capabilities("junie");
    let unsupported = |source| AcpModelSourceCapability::Unsupported {
        source,
        reason: AcpModelSourceRejectionReason::UnsupportedCli,
    };
    assert!(capabilities.contains(&unsupported(AcpModelSource::CliLocal)));
}

#[cfg(target_arch = "x86_64")]
#[test]
fn junie_macos_intel_rejects_session_model_during_gateway_selection() {
    let capabilities = super::super::capabilities("junie");
    assert_eq!(
        crate::acp::source_selection::validate_source_capability(
            &capabilities,
            AcpModelSource::SessionModel,
        ),
        Err(AcpModelSourceRejectionReason::UnsupportedCli)
    );
}

#[test]
fn junie_macos_rejects_unreviewed_entry_before_staging_the_relay() {
    let workspace = tempfile::tempdir().unwrap();
    let config = agent_config::schema::AcpAgentConfig {
        command: workspace.path().join("junie").to_string_lossy().into_owned(),
        args: vec!["--acp=true".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:junie".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    let mut profile = AcpLaunchProfile::new(&config, identity).unwrap();
    profile.model_supports_tool_call = true;
    let initial_env = profile.config().env.clone();

    assert!(
        configure(&mut profile, "http://127.0.0.1:12345", workspace.path().to_str().unwrap())
            .is_err()
    );
    assert_eq!(profile.config().env, initial_env);
    assert!(!profile.directory().join("junie.json").exists());
    assert!(profile.session_model_id.is_none());
}
