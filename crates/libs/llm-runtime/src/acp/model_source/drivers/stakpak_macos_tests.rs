use super::{AcpLaunchProfile, configure};

#[test]
fn acp_macos_stakpak_rejects_unreviewed_launch_before_writing_relay_credentials() {
    let workspace = tempfile::tempdir().unwrap();
    let command = workspace.path().join("stakpak");
    std::fs::write(&command, b"unreviewed fixture").unwrap();
    let config = agent_config::schema::AcpAgentConfig {
        command: command.to_str().unwrap().into(),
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
    let error =
        configure(&mut profile, "http://127.0.0.1:12345/", workspace.path().to_str().unwrap())
            .unwrap_err();

    assert_eq!(error.to_string(), "Stakpak requires the installed reviewed source build");
    assert!(!profile.directory().join(".stakpak").exists());
    assert!(!profile.config().env.contains_key("SHIJU_STAKPAK_RUNTIME"));
    assert!(profile.session_model_id.is_none());
}

#[cfg(target_arch = "x86_64")]
#[test]
fn acp_macos_stakpak_intel_keeps_only_cli_local() {
    use crate::acp::source_selection::validate_source_capability;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    let capabilities = super::super::capabilities("stakpak");
    assert_eq!(
        capabilities,
        [
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ],
    );
    assert_eq!(
        validate_source_capability(&capabilities, Source::SessionModel),
        Err(Reason::UnsupportedCli)
    );
    assert_eq!(validate_source_capability(&capabilities, Source::CliLocal), Ok(()));
}
