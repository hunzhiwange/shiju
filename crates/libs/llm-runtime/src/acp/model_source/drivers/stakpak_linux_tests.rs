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
fn acp_linux_stakpak_refuses_relay_credentials_for_explicit_overlay() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "/fixture/acp-runtime/stakpak-0.3.88-model-source-v4/stakpak".into(),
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
