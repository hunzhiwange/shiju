use super::{AcpLaunchProfile, configure};
use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_stakpak_exposes_only_cli_local() {
    assert_eq!(
        super::super::capabilities("stakpak"),
        [
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ],
    );
    assert!(model_source::validate_linux_session_model_target("stakpak").is_err());
    assert!(skill_mounts::validate("stakpak", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("stakpak", source, true).is_err());
    }
}

#[test]
fn acp_linux_stakpak_keeps_chat_protocol_with_responses_model() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("stakpak", &api).unwrap(),
        model_protocols::ModelProtocol::Chat
    );
}

#[test]
fn acp_linux_stakpak_requires_full_grant_for_native_cli() {
    assert!(acp_client::AcpClient::ensure_desktop_native_access("stakpak", false).is_err());
    assert!(acp_client::AcpClient::ensure_desktop_native_access("stakpak", true).is_ok());
}

#[test]
fn acp_linux_stakpak_refuses_relay_credentials_for_explicit_overlay() {
    assert_relay_credentials_rejected(
        "/fixture/acp-runtime/stakpak-0.3.88-model-source-v4/stakpak",
    );
}

#[test]
fn acp_linux_stakpak_refuses_relay_credentials_for_stock_cli() {
    // A verified CLI-local install does not supply managed process isolation.
    assert_relay_credentials_rejected(
        "/fixture/acp-runtime/stakpak-0.3.88-linux-cli-local/stakpak",
    );
}

fn assert_relay_credentials_rejected(command: &str) {
    let config = agent_config::schema::AcpAgentConfig {
        command: command.into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:stakpak".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    let mut profile = AcpLaunchProfile::new(&config, identity).unwrap();
    assert!(
        configure(&mut profile, "http://127.0.0.1:12345/", "/workspace")
            .unwrap_err()
            .to_string()
            .contains("requires reviewed Linux isolation")
    );
    assert!(!profile.directory().join(".stakpak").exists());
    assert!(!profile.config().env.contains_key("SHIJU_STAKPAK_RUNTIME"));
    assert!(profile.session_model_id.is_none());
}
