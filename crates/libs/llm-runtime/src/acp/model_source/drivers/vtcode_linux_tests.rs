use super::{AcpLaunchProfile, configure};
use crate::acp::model_source::{connection_launch_config, launch_identity, prepare_profile};
use agent_config::schema::AcpAgentConfig;
use model_transport::RelayIdentity;

fn builtin_config(command: &str) -> AcpAgentConfig {
    let spec = acp_agent_registry::resolve_agent_spec("vtcode").unwrap();
    AcpAgentConfig {
        command: command.into(),
        args: vec!["acp".into()],
        env: spec.env,
    }
}

#[test]
fn acp_linux_vtcode_default_and_explicit_launch_share_the_bound_environment() {
    let default = builtin_config("/reviewed/vtcode");
    let explicit = AcpAgentConfig {
        env: Default::default(),
        ..default.clone()
    };
    for config in [&default, &explicit] {
        let launch = connection_launch_config("vtcode", config).unwrap();
        assert_eq!(launch.command, config.command);
        assert_eq!(launch.args, ["acp"]);
        assert!(launch.env.is_empty());
    }
    assert_eq!(default.env["VT_ACP_ENABLED"], "1");
    assert_eq!(default.env["VT_ACP_ZED_ENABLED"], "1");
    assert!(connection_launch_config("claude", &default).is_err());
}

#[test]
fn acp_linux_vtcode_bound_launch_rejects_user_environment() {
    let default = builtin_config("/reviewed/vtcode");
    for (key, value) in [
        ("VT_ACP_ENABLED", "0"),
        ("VT_ACP_ZED_ENABLED", "false"),
        ("OPENAI_API_KEY", "fixture"),
        (crate::acp::model_source::profile::REFERENCE_ENV, "forged"),
    ] {
        let mut config = default.clone();
        config.env.insert(key.into(), value.into());
        assert!(connection_launch_config("vtcode", &config).is_err());
    }
    let mut incomplete = default;
    incomplete.env.remove("VT_ACP_ZED_ENABLED");
    assert!(connection_launch_config("vtcode", &incomplete).is_err());

    let different_args = AcpAgentConfig {
        args: vec!["chat".into()],
        ..builtin_config("/reviewed/vtcode")
    };
    assert!(connection_launch_config("vtcode", &different_args).is_err());
}

#[test]
fn acp_linux_vtcode_bound_launch_still_requires_verified_artifacts() {
    let mut model = crate::convert_test_support::test_model(
        "fixture",
        "openai-compatible",
        "http://127.0.0.1:1/v1",
        "selected",
        "Selected",
    );
    model.capabilities.catalog_execution = Some(model_types::CatalogExecutionCapabilities {
        input: None,
        tool_calls_unsupported: false,
        connection: Some(model_types::ModelConnectionRef {
            id: "fixture".into(),
            revision: "1".into(),
        }),
    });
    let root = tempfile::tempdir().unwrap();
    let executable = root.path().join("vtcode");
    std::fs::write(&executable, b"not the reviewed executable").unwrap();
    let default = builtin_config(executable.to_str().unwrap());
    let explicit = AcpAgentConfig {
        env: Default::default(),
        ..default.clone()
    };
    let rejection = |config: &AcpAgentConfig| {
        let identity =
            launch_identity(Default::default(), "project".into(), "vtcode", &model, "fixture");
        prepare_profile("vtcode", config, &model, identity, || {
            panic!("unreviewed VT Code reached private state preparation")
        })
        .err()
        .unwrap()
        .to_string()
    };
    let error = rejection(&default);
    assert_eq!(error, rejection(&explicit));
    assert!(error.contains("verified Linux session_model launch") || error.contains("reviewed"));
}

#[test]
fn acp_linux_vtcode_readonly_config_enables_acp_without_host_environment() {
    let bearer = "a".repeat(64);
    let config = super::linux_request_config(
        &bearer,
        "providers_whitelist = [\"selected-provider\"]\n[agent]\ndefault_model = \"selected\"\n",
    );
    assert!(config.starts_with(&format!("# shiju-relay-bearer = {bearer}\n")));
    let parsed: toml::Value = toml::from_str(&config).unwrap();
    assert_eq!(parsed["acp"]["enabled"].as_bool(), Some(true));
    assert_eq!(parsed["acp"]["zed"]["enabled"].as_bool(), Some(true));
    assert_eq!(parsed["acp"]["zed"]["transport"].as_str(), Some("stdio"));
    assert_eq!(parsed["agent"]["default_model"].as_str(), Some("selected"));
    assert_eq!(parsed["providers_whitelist"][0].as_str(), Some("selected-provider"));
}

#[test]
fn acp_linux_vtcode_rejects_session_model_but_preserves_cli_local() {
    use crate::acp::source_selection::validate_source_capability;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceRejectionReason as Reason,
    };

    // Stock CLI installation must not publish the unreviewed managed candidate.
    assert!(super::super::linux_driver("vtcode").is_none());
    let capabilities = super::super::capabilities("vtcode");
    assert_eq!(
        validate_source_capability(&capabilities, Source::SessionModel),
        Err(Reason::UnsupportedCli)
    );
    assert_eq!(validate_source_capability(&capabilities, Source::CliLocal), Ok(()));
}

#[test]
fn acp_linux_vtcode_unreviewed_launch_creates_no_model_config_or_sandbox() {
    let mut profile = AcpLaunchProfile::new_for_agent(
        "vtcode",
        &AcpAgentConfig {
            command: "/unreviewed/vtcode".into(),
            args: vec!["acp".into()],
            ..Default::default()
        },
        RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: "vtcode-linux-rejected".into(),
            provider: "provider".into(),
            model: "model".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.model_supports_tool_call = true;
    let environment = profile.config().env.clone();

    let error = configure(&mut profile, "http://127.0.0.1:1", "/unused").unwrap_err();
    assert_eq!(error.to_string(), "No matching reviewed host ACP executable for this Linux target");
    assert_eq!(std::fs::read_dir(profile.directory()).unwrap().count(), 0);
    assert_eq!(profile.config().env, environment);
    assert!(profile.vtcode_linux_sandbox.is_none());
    assert!(profile.session_model_id.is_none());
}
