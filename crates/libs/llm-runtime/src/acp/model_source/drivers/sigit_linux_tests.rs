use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

const AGENT: &str = "sigit";

#[test]
fn acp_linux_sigit_does_not_discover_or_advertise_the_private_candidate() {
    assert!(!acp_agent_registry::builtin_agent_install_supported(AGENT));
    assert!(acp_agent_registry::manual_install_commands(AGENT).is_empty());
    assert!(acp_agent_registry::reviewed_agent_command(AGENT).unwrap().is_none());
    let args = ["--acp".into()];
    for command in ["sigit", "/opt/bin/sigit"] {
        assert!(acp_agent_registry::verify_linux_acp_installation(AGENT, command, &args).is_err());
    }
    assert!(model_source::validate_linux_session_model_target(AGENT).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(
            super::super::capabilities(AGENT)
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
    }
}

#[test]
fn acp_linux_sigit_keeps_chat_wire_for_a_responses_model() {
    let api = serde_json::from_value(serde_json::json!({
        "id": "fixture",
        "adapter": "openai-responses",
        "url": "https://example.invalid/v1/responses"
    }))
    .unwrap();
    assert_eq!(
        super::super::source_protocol(AGENT, &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn acp_linux_sigit_rejects_candidate_launch_with_pinned_args() {
    let error = model_source::verify_session_model_launch(
        AGENT,
        "/private/sigit-1.7.10-model-source-v6/sigit",
        &["--acp".into()],
    )
    .unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
}

#[test]
fn acp_linux_sigit_rejects_explicit_skill_and_mcp_selections() {
    assert!(skill_mounts::validate(AGENT, false).is_ok());
    assert!(skill_mounts::validate(AGENT, true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp(AGENT, source, false).is_ok());
        assert!(request::validate_linux_session_mcp(AGENT, source, true).is_err());
    }
}

#[test]
fn acp_linux_sigit_readonly_route_waits_for_independent_release_approval() {
    assert!(super::linux_driver().is_none());
    assert!(!acp_agent_registry::is_linux_session_runtime_entry(
        AGENT,
        std::path::Path::new("/private/sigit-1.7.10-linux-readonly-v7/package/sigit"),
    ));
}
