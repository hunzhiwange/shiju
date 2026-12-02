use crate::acp::{config, controls, model_source::drivers, request, skill_mounts};
use serde_json::json;

use crate::convert_test_support as models;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
};

#[test]
fn acp_platform_dispatch_contract_preserves_native_options_and_rejects_mounts() {
    for agent in
        ["corust-agent", "junie", "omp", "stakpak", "vtcode", "mimo-code", "poolside", "trae"]
    {
        let spec = acp_agent_registry::resolve_agent_spec(agent).unwrap();
        assert!(!spec.command.is_empty(), "{agent}");
        let mut options = Default::default();
        let host = controls::Host {
            tenant: || unreachable!(),
            open: |_, _| unreachable!(),
            session_name: |_| unreachable!(),
            verified_release: drivers::verified_release,
            capabilities: drivers::capabilities,
        };
        controls::annotate_model_source(&host, &mut options, agent);
        assert!(
            options
                .model_source_capabilities
                .contains(&Capability::Supported { source: Source::CliLocal }),
            "{agent}"
        );
        assert!(
            options.model_source_capabilities.iter().any(|capability| matches!(
                capability,
                Capability::Unsupported { source: Source::SessionModel, .. }
            )),
            "{agent}"
        );
        assert!(skill_mounts::validate(agent, true).is_err(), "{agent}");
        assert!(acp_client::AcpClient::ensure_desktop_native_access(agent, false).is_err());
        assert!(acp_client::AcpClient::ensure_desktop_native_access(agent, true).is_ok());
        assert!(
            request::validate_linux_session_mcp(agent, Source::CliLocal, false).is_ok(),
            "{agent}"
        );
        assert!(
            request::validate_linux_session_mcp(agent, Source::CliLocal, true).is_err(),
            "{agent}"
        );
    }
}

#[test]
fn acp_platform_dispatch_contract_resolves_native_config_and_session_options() {
    let model = models::test_model(
        "fixture",
        "openai-compatible",
        "http://127.0.0.1:34567/v1",
        "selected",
        "Selected",
    );
    let host_config = agent_config::schema::Config::default();
    let registry = acp_agent_registry::built_in_agent_specs();
    assert_eq!(registry.len(), 41);

    for (agent, spec) in registry {
        let options = json!({
            "acp_agent": agent,
            "acp_session_model": "native-option",
            "acp_session_mode": "default",
            "acp_session_config": {"fixture_option": "chosen"},
        });
        let (resolved, cfg) = config::lookup_acp_command(&host_config, &model, &options).unwrap();
        assert_eq!(resolved, agent);
        assert_eq!(cfg.command, spec.command, "{agent}");
        let parsed = config::parse_acp_options::<()>(&options, &agent, &cfg).unwrap();
        assert_eq!(parsed.session_mode.as_deref(), Some("default"), "{agent}");
        assert_eq!(
            parsed.session_options.unwrap().model.as_deref(),
            Some("native-option"),
            "{agent}",
        );
        assert_eq!(
            parsed.session_config_options,
            [("fixture_option".to_owned(), "chosen".to_owned())]
        );
    }

    assert!(
        config::lookup_acp_command(
            &host_config,
            &model,
            &json!({"acp_agent": "unknown-acp-platform-test"}),
        )
        .is_none()
    );
}

#[test]
fn acp_platform_dispatch_contract_glm_requires_supported_managed_projection_target() {
    assert!(
        request::validate_linux_session_mcp("glm-acp-agent", Source::SessionModel, false).is_ok()
    );
    assert_eq!(
        request::validate_linux_session_mcp("glm-acp-agent", Source::SessionModel, true).is_ok(),
        cfg!(all(target_os = "linux", target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")))
    );
    assert_eq!(
        skill_mounts::validate("glm-acp-agent", true).is_ok(),
        cfg!(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))
    );
}

#[test]
fn acp_platform_dispatch_contract_iflow_and_amp_keep_public_gate() {
    for agent in ["iflow", "amp-acp"] {
        assert!(drivers::capabilities(agent).iter().any(|capability| matches!(
            capability,
            Capability::Unsupported { source: Source::SessionModel, .. }
        )));
    }
    assert!(request::validate_linux_session_mcp("iflow", Source::SessionModel, false).is_ok());
    assert!(request::validate_linux_session_mcp("iflow", Source::SessionModel, true).is_ok());
    assert!(request::validate_linux_session_mcp("iflow", Source::CliLocal, true).is_err());
    assert!(request::validate_linux_session_mcp("pi", Source::CliLocal, true).is_err());
    assert!(skill_mounts::validate("pi", true).is_err());
}

#[test]
fn acp_linux_dispatch_contract_sources_and_mounts_are_independent() {
    for agent in ["glm-acp-agent", "iflow", "vtcode", "amp-acp", "claude", "codex"] {
        let session_model = matches!(agent, "glm-acp-agent" | "iflow");
        assert_eq!(
            crate::acp::model_source::validate_linux_session_model_target(agent).is_ok(),
            session_model,
            "{agent}"
        );
        assert_eq!(skill_mounts::validate(agent, true).is_ok(), session_model, "{agent}");
        assert!(skill_mounts::validate(agent, false).is_ok(), "{agent}");
        assert_eq!(
            request::validate_linux_session_mcp(agent, Source::SessionModel, true).is_ok(),
            session_model,
            "{agent}"
        );
        assert_eq!(
            request::validate_linux_session_mcp(agent, Source::CliLocal, true).is_ok(),
            agent == "glm-acp-agent",
            "{agent}"
        );
        assert_eq!(
            drivers::capabilities(agent).contains(&Capability::Supported { source: Source::CliLocal }),
            agent != "amp-acp",
            "{agent}"
        );
    }
}

#[test]
fn acp_linux_dispatch_contract_vendor_mounts_require_a_registered_driver() {
    assert!(drivers::linux_driver("unregistered-fixture").is_none());
    for agent in ["aionrs", "auggie", "autohand"] {
        let mounts = skill_mounts::linux_mounts(agent);
        if drivers::linux_driver(agent).is_none() {
            assert!(mounts.skills.is_none() && mounts.mcp.is_none(), "{agent}");
            assert!(!drivers::capabilities(agent).contains(&Capability::Supported {
                source: Source::SessionModel,
            }), "{agent}");
        }
        assert_eq!(skill_mounts::validate(agent, true).is_ok(), mounts.skills.is_some(), "{agent}");
        assert_eq!(
            request::validate_linux_session_mcp(agent, Source::SessionModel, true).is_ok(),
            mounts.mcp.is_some(), "{agent}",
        );
        assert!(request::validate_linux_session_mcp(agent, Source::CliLocal, true).is_err());
    }
}

#[test]
fn acp_linux_dispatch_contract_driver_verifies_entry_arguments_and_host() {
    let root = tempfile::tempdir().unwrap();
    let entry = root.path().join("entry");
    let other = root.path().join("other");
    std::fs::write(&entry, "reviewed").unwrap();
    std::fs::write(&other, "reviewed").unwrap();
    let command = entry.to_str().unwrap();
    let args = vec!["acp".into()];
    let mut config = agent_config::schema::AcpAgentConfig {
        command: command.into(),
        args: args.clone(),
        ..Default::default()
    };
    let driver = drivers::LinuxDriver {
        protocol: model_protocols::ModelProtocol::Chat,
        verify_host: |config| {
            anyhow::ensure!(
                std::fs::read(&config.command)?.as_slice() == b"reviewed",
                "artifact changed"
            );
            anyhow::ensure!(config.env.is_empty(), "host isolation unavailable");
            Ok(())
        },
        configure: |_, _, _| unreachable!(),
    };
    let verify = |config| driver.verify_entry("fixture", config, command, &args);
    assert!(verify(&config).is_ok());
    config.command = other.to_str().unwrap().into();
    assert!(verify(&config).is_err());
    config.command = command.into();
    config.args.clear();
    assert!(verify(&config).is_err());
    config.args = args.clone();
    config.env.insert("invalid".into(), "value".into());
    assert!(verify(&config).is_err());
    config.env.clear();
    std::fs::write(&entry, "modified").unwrap();
    assert!(verify(&config).is_err());
}

#[tokio::test]
async fn acp_linux_dispatch_contract_mcp_requires_a_revocable_projection() {
    use crate::acp::model_source::{launch_identity, profile::AcpLaunchProfile};
    let model = models::test_model(
        "fixture", "openai-compatible", "http://127.0.0.1:34567/v1", "selected", "Selected",
    );
    let identity = launch_identity(Default::default(), "project".into(), "fixture", &model, "session");
    let mut profile = AcpLaunchProfile::new(&Default::default(), identity).unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let missing_lease = skill_mounts::prepare_linux_mcp(
        |_, _, _| Box::pin(async { Ok(()) }), &mut profile, cwd.path(), &[],
    ).await;
    assert!(missing_lease.unwrap_err().to_string().contains("lease"));

    let missing_projection = skill_mounts::prepare_linux_mcp(
        |profile, _, _| Box::pin(async move {
            profile.managed_mcp_current = Some(std::sync::Arc::new(|| true));
            Ok(())
        }),
        &mut profile, cwd.path(), &[],
    ).await;
    assert!(missing_projection.unwrap_err().to_string().contains("projection"));
}

#[test]
fn acp_linux_dispatch_contract_unverified_entry_cannot_prepare_or_recover() {
    use crate::acp::model_source::{launch_identity, prepare_profile};
    let model = models::test_model(
        "fixture", "openai-compatible", "http://127.0.0.1:34567/v1", "selected", "Selected",
    );
    let root = tempfile::tempdir().unwrap();
    let executable = root.path().join("unreviewed");
    let config = agent_config::schema::AcpAgentConfig {
        command: executable.to_str().unwrap().into(),
        ..Default::default()
    };
    let prepare = |agent| {
        let identity = launch_identity(Default::default(), "project".into(), agent, &model, "recovered");
        prepare_profile(agent, &config, &model, identity, || {
            panic!("invalid Linux launch reached private state preparation")
        })
    };
    assert!(prepare("glm-acp-agent").is_err());
    std::fs::write(executable, "#!/bin/sh\nexit 0\n").unwrap();
    for agent in ["glm-acp-agent", "iflow", "vtcode", "amp-acp", "codex"] {
        assert!(prepare(agent).is_err(), "{agent}");
    }
}

#[tokio::test]
#[ignore = "requires Node.js and access to the pinned GLM npm release"]
async fn acp_linux_dispatch_contract_glm_install_and_recovery_recheck() {
    use crate::acp::model_source::{configure_profile, launch_identity, prepare_profile};
    use acp_types::PermissionMode;
    use std::{path::PathBuf, process::Command};

    const AGENT: &str = "glm-acp-agent";
    const ISOLATED_ROOT: &str = "SHIJU_TEST_LINUX_DISPATCH_GLM_ROOT";
    let Some(root) = std::env::var_os(ISOLATED_ROOT).map(PathBuf::from) else {
        let root = tempfile::tempdir().unwrap();
        let test = std::thread::current().name().unwrap().to_owned();
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", &test])
            .env(ISOLATED_ROOT, root.path())
            .env("VIBEWINDOW_CONFIG_DIR", root.path())
            .status()
            .unwrap();
        assert!(status.success(), "{status}");
        return;
    };
    let advertised = || {
        drivers::capabilities(AGENT).contains(&Capability::Supported { source: Source::SessionModel })
    };
    assert!(!advertised());
    acp_agent_registry::install_builtin_agent(AGENT).await.unwrap();
    assert!(advertised());

    let model = models::test_model(
        "fixture", "openai-compatible", "http://127.0.0.1:34567/v1", "selected", "Selected",
    );
    let (_, config) = config::lookup_acp_command(
        &Default::default(), &model, &json!({"acp_agent": AGENT}),
    ).unwrap();
    let identity = || launch_identity(Default::default(), "project".into(), AGENT, &model, "session");
    let mut incompatible = model.clone();
    incompatible.api.protocols = Some(vec![]);
    assert!(prepare_profile(AGENT, &config, &incompatible, identity(), || {
        panic!("incompatible model reached private state preparation")
    }).is_err());
    let mut profile = prepare_profile(AGENT, &config, &model, identity(), || root.clone()).unwrap();
    configure_profile(
        AGENT, &mut profile, "http://127.0.0.1:34567", root.to_str().unwrap(), &Default::default(),
    ).await.unwrap();
    assert_eq!(profile.config().env["ACP_GLM_BASE_URL"], "http://127.0.0.1:34567/v1");

    let check_skill = |source, mode| {
        request::validate_linux_skill_launch(AGENT, source, &config, mode, false, false, false)
    };
    assert!(check_skill(Source::SessionModel, Some(PermissionMode::ApproveReads)).is_ok());
    assert!(check_skill(Source::CliLocal, Some(PermissionMode::ApproveReads)).is_err());
    assert!(check_skill(Source::SessionModel, Some(PermissionMode::DenyAll)).is_err());
    let wrong_args = agent_config::schema::AcpAgentConfig {
        args: vec!["--unexpected".into()],
        ..config.clone()
    };
    assert!(prepare_profile(AGENT, &wrong_args, &model, identity(), || root.clone()).is_err());

    std::fs::write(&config.command, "tampered").unwrap();
    assert!(!advertised());
    assert!(check_skill(Source::SessionModel, Some(PermissionMode::ApproveReads)).is_err());
    assert!(prepare_profile(AGENT, &config, &model, identity(), || {
        panic!("recovered launch accepted a modified artifact")
    }).is_err());
}
