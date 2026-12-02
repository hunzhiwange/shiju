use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_hermes_keeps_chat_as_client_protocol() {
    for (adapter, url) in [
        ("openai-compatible", "https://example.invalid/v1"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = ApiInfo {
            id: "fixture-hermes-model".into(),
            url: url.into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("hermes", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_hermes_requires_reviewed_runtime_for_each_model_source() {
    assert_eq!(acp_agent_registry::reviewed_agent_command("hermes").unwrap(), None);
    let capabilities = super::super::capabilities("hermes");
    let args = ["acp".into()];
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            capabilities
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch(
                "hermes",
                "hermes.exe",
                &args,
                session_model
            )
            .unwrap_err(),
            "当前 Windows 架构暂无受审 ACP 托管制品"
        );
    }
}

#[test]
fn windows_hermes_rejects_unreviewed_skill_mount() {
    assert!(crate::acp::skill_mounts::validate("hermes", false).is_ok());
    assert!(crate::acp::skill_mounts::validate("hermes", true).is_err());
}
