use super::*;

#[test]
fn mimo_code_routes_only_through_the_reviewed_chat_transport() {
    let api = model_types::ApiInfo {
        id: "selected-model".into(),
        adapter: "openai-compatible".into(),
        url: "https://example.invalid/v1/chat/completions".into(),
        protocols: None,
    };
    assert_eq!(source_protocol("mimo-code", &api).unwrap(), model_protocols::ModelProtocol::Chat,);
    assert_eq!(verified_release("mimo-code"), Some("0.1.17"));
}

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
#[test]
fn mimo_code_intel_rejects_session_model_selection() {
    use crate::acp::source_selection::validate_source_capability;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceRejectionReason as Reason,
    };

    let capabilities = capabilities("mimo-code");
    assert_eq!(
        validate_source_capability(&capabilities, Source::SessionModel),
        Err(Reason::UnsupportedCli)
    );
    assert_eq!(validate_source_capability(&capabilities, Source::CliLocal), Ok(()));
}

#[test]
fn windows_mimo_code_rejects_an_unreviewed_launch_before_exposing_credentials() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "mimo".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:mimo-code".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    let mut profile = AcpLaunchProfile::new(&config, identity).unwrap();
    let error = mimo_code::configure(&mut profile, "http://127.0.0.1:12345/", "/workspace");
    #[cfg(target_os = "linux")]
    assert_eq!(
        error.unwrap_err().to_string(),
        "Managed MiMo Code requires reviewed Linux process and MCP sandboxing"
    );
    #[cfg(windows)]
    assert_eq!(
        error.unwrap_err().to_string(),
        "Managed MiMo Code requires a reviewed Windows process and MCP sandbox"
    );
    #[cfg(not(any(target_os = "linux", windows)))]
    assert!(error.is_err());
    assert!(!profile.config().env.contains_key("SHIJU_MIMO_RELAY_TOKEN"));
    assert!(!profile.directory().join("mimocode.json").exists());
}
