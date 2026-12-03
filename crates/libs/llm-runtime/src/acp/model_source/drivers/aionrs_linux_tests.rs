use super::super::{capabilities, linux_driver};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
};

#[test]
fn acp_linux_aionrs_registers_only_the_read_only_chat_model_path() {
    if !crate::acp::model_source::LINUX_GNU {
        return;
    }
    assert!(!acp_agent_registry::builtin_agent_install_supported("aionrs"));
    let driver = linux_driver("aionrs").unwrap();
    assert_eq!(driver.protocol, model_protocols::ModelProtocol::Chat);
    assert!(crate::acp::model_source::validate_linux_session_model_target("aionrs").is_ok());
    assert!(crate::acp::skill_mounts::validate("aionrs", true).is_err());
    let mounts = crate::acp::skill_mounts::linux_mounts("aionrs");
    assert!(mounts.skills.is_none());
    assert!(mounts.mcp.is_none());
}

#[test]
fn acp_linux_aionrs_rejects_launch_overrides_before_binding_credentials() {
    if !crate::acp::model_source::LINUX_GNU {
        return;
    }
    let driver = linux_driver("aionrs").unwrap();
    for config in [
        agent_config::schema::AcpAgentConfig {
            command: "/usr/bin/true".into(),
            args: vec!["--override".into()],
            ..Default::default()
        },
        agent_config::schema::AcpAgentConfig {
            command: "/usr/bin/true".into(),
            env: std::collections::HashMap::from([("API_KEY".into(), "foreign".into())]),
            ..Default::default()
        },
    ] {
        assert!((driver.verify_host)(&config).is_err());
    }
    // A registered driver alone cannot publish availability without a verified installation.
    if !acp_agent_registry::reviewed_agent_command("aionrs").is_ok_and(|entry| entry.is_some()) {
        assert!(
            !capabilities("aionrs")
                .contains(&Capability::Supported { source: Source::SessionModel })
        );
    }
}

#[test]
fn acp_linux_aionrs_unreviewed_engine_exposes_neither_model_source() {
    assert!(!capabilities("aionrs").contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(
        !capabilities("aionrs").contains(&Capability::Supported { source: Source::SessionModel })
    );
}
