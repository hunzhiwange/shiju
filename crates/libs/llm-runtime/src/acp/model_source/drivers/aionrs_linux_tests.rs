use super::super::{capabilities, linux_driver};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
};

#[test]
fn acp_linux_aionrs_registers_source_recipe_and_gates_uninstalled_mounts() {
    if !crate::acp::model_source::LINUX_GNU {
        return;
    }
    let driver = linux_driver("aionrs").unwrap();
    assert_eq!(driver.protocol, model_protocols::ModelProtocol::Chat);
    assert!(crate::acp::model_source::validate_linux_session_model_target("aionrs").is_ok());
    let installed =
        acp_agent_registry::reviewed_agent_command("aionrs").is_ok_and(|entry| entry.is_some());
    // Once source pins exist, installation also needs the packaged sibling.
    // Unit-test executables need not carry that companion beside themselves.
    if installed {
        assert!(acp_agent_registry::builtin_agent_install_supported("aionrs"));
    }
    assert_eq!(crate::acp::skill_mounts::validate("aionrs", true).is_ok(), installed);
    let mounts = crate::acp::skill_mounts::linux_mounts("aionrs");
    assert_eq!(mounts.skills.is_some(), installed);
    assert_eq!(mounts.mcp.is_some(), installed);
}

#[test]
fn acp_linux_aionrs_rejects_launch_overrides_before_binding_credentials() {
    if !crate::acp::model_source::LINUX_GNU {
        return;
    }
    let driver = linux_driver("aionrs").unwrap();
    for config in [
        // Fixed arguments and a clean environment still require a reviewed host
        // installation or a live, attested Derived lease.
        agent_config::schema::AcpAgentConfig {
            command: "/usr/bin/true".into(),
            ..Default::default()
        },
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
    if !acp_agent_registry::reviewed_agent_command("aionrs").is_ok_and(|entry| entry.is_some()) {
        assert!(
            !capabilities("aionrs")
                .contains(&Capability::Supported { source: Source::SessionModel })
        );
    }
}

#[test]
fn acp_linux_aionrs_discovered_availability_is_fixed_but_does_not_authorize_launch() {
    use super::super::linux_aionrs::verify_discovered_entry;
    let root = tempfile::tempdir().unwrap();
    let entry = root.path().canonicalize().unwrap().join("aionrs-acp");
    std::fs::write(&entry, b"not a reviewed executable").unwrap();
    let mut config = agent_config::schema::AcpAgentConfig {
        command: entry.to_string_lossy().into_owned(),
        ..Default::default()
    };
    assert!(verify_discovered_entry(&config).is_ok());
    if let Some(driver) = linux_driver("aionrs") {
        assert!((driver.verify_host)(&config).is_err());
    }
    config.args.push("--override".into());
    assert!(verify_discovered_entry(&config).is_err());
    config.args.clear();
    config.env.insert(crate::acp::model_source::profile::REFERENCE_ENV.into(), "old".into());
    assert!(verify_discovered_entry(&config).is_err());
    config.env.clear();
    config.command = "relative/aionrs-acp".into();
    assert!(verify_discovered_entry(&config).is_err());
    config.command = entry.to_string_lossy().into_owned();
    std::fs::remove_file(&entry).unwrap();
    assert!(verify_discovered_entry(&config).is_err());
}
