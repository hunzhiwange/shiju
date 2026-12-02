use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_deepagents_production_gates_stay_closed_for_the_v6_candidate() {
    if cfg!(target_os = "linux") {
        assert!(!super::supports_session_view_target());
        let error = model_source::validate_linux_session_model_target("deepagents").unwrap_err();
        assert_eq!(error.to_string(), "deepagents: no verified Linux session_model launch");
        let capabilities = super::super::capabilities("deepagents");
        assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
        assert!(capabilities.contains(&Capability::Unsupported {
            source: Source::SessionModel,
            reason: Reason::UnsupportedCli,
        }));
        assert!(skill_mounts::validate("deepagents", false).is_ok());
        assert!(skill_mounts::validate("deepagents", true).is_err());
        for source in [Source::CliLocal, Source::SessionModel] {
            assert!(request::validate_linux_session_mcp("deepagents", source, false).is_ok());
            assert!(request::validate_linux_session_mcp("deepagents", source, true).is_err());
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_deepagents_explicit_entry_cannot_bypass_session_model_gate() {
    // A local install or private v6 overlay is not a reviewed session-model host.
    // Reject before executable lookup, even when the selected-model flags match.
    for command in [
        "deepagents-acp",
        "/fixture/config/acp-runtime/deepagents-0.1.42-model-source-v5/node_modules/.bin/deepagents-acp",
        "/fixture/config/acp-runtime/deepagents-0.1.42-model-source-v6/node_modules/.bin/deepagents-acp",
    ] {
        for args in [
            vec![],
            vec![
                "--model".into(),
                "openai:fixture-deepagents-chat".into(),
                "--workspace".into(),
                "/fixture/workspace".into(),
            ],
        ] {
            let error = model_source::verify_session_model_launch("deepagents", command, &args)
                .unwrap_err();
            assert_eq!(error.to_string(), "deepagents: no verified Linux session_model launch");
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_deepagents_preserves_chat_wire_for_both_connection_protocols() {
    for (id, adapter, endpoint) in [
        ("fixture-deepagents-chat", "openai-compatible", "chat/completions"),
        ("gpt-6.1-sol", "openai-responses", "responses"),
    ] {
        let api = serde_json::from_value(serde_json::json!({
            "id": id,
            "adapter": adapter,
            "url": format!("https://example.invalid/v1/{endpoint}")
        }))
        .unwrap();
        assert_eq!(
            super::super::source_protocol("deepagents", &api).unwrap(),
            model_protocols::ModelProtocol::Chat
        );
    }
}
