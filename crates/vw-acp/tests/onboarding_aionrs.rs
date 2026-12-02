//! Contract checks; external protocol acceptance must also be run before release.
use std::process::Command;

#[test]
fn acp_onboarding_aionrs_registry_contract() {
    let spec = vw_acp::resolve_agent_spec("aionrs").unwrap();
    assert_eq!(spec.display_name, "aionrs");
    #[cfg(not(windows))]
    assert!(std::path::Path::new(&spec.command).file_stem().unwrap() == "aionrs-acp");
    assert!(spec.args.is_empty());
    for platform in [config_acp_install::AcpInstallPlatform::Unix, config_acp_install::AcpInstallPlatform::Windows] {
        assert!(config_acp_install::acp_install_command_for_platform("aionrs", platform).is_none());
    }
}

#[test]
fn acp_linux_aionrs_prints_the_bridge_version_without_an_engine() {
    let output = Command::new(env!("CARGO_BIN_EXE_aionrs-acp"))
        .env_clear()
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        std::str::from_utf8(&output.stdout).unwrap().trim_end(),
        concat!("aionrs-acp ", env!("CARGO_PKG_VERSION"))
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn acp_linux_aionrs_rejects_non_version_arguments() {
    for args in [
        &["--help"][..],
        &[""][..],
        &["--version", "--help"][..],
        &["--help", "--version"][..],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_aionrs-acp"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert!(output.stdout.is_empty());
    }
}

#[cfg(windows)]
#[test]
fn windows_aionrs_rejects_partial_managed_environment_before_serving() {
    for key in [
        "SHIJU_AIONRS_SANDBOX",
        "SHIJU_AIONRS_MCP",
        "SHIJU_AIONRS_MCP_TOKEN",
        "SHIJU_AIONRS_STATE",
        "SHIJU_AIONRS_SKILL_ROOT",
        "SHIJU_AIONRS_WORKSPACE",
        "SHIJU_AIONRS_WRITE_ROOT",
        "SHIJU_AIONRS_READ_ONLY_SKILLS",
    ] {
        for value in ["", "unused"] {
            let output = Command::new(env!("CARGO_BIN_EXE_aionrs-acp"))
                .env_clear()
                .env(key, value)
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(1), "{key}={value:?}");
            assert!(output.stdout.is_empty(), "{key}={value:?}");
            assert_eq!(
                std::str::from_utf8(&output.stderr).unwrap().trim_end(),
                "aionrs managed execution requires a reviewed Windows isolation transport",
                "{key}={value:?}",
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn windows_aionrs_version_remains_available_with_managed_environment() {
    let output = Command::new(env!("CARGO_BIN_EXE_aionrs-acp"))
        .env_clear()
        .env("SHIJU_AIONRS_SANDBOX", "unused.sb")
        .env("SHIJU_AIONRS_MCP_TOKEN", "unused")
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        std::str::from_utf8(&output.stdout).unwrap().trim_end(),
        concat!("aionrs-acp ", env!("CARGO_PKG_VERSION")),
    );
    assert!(output.stderr.is_empty());
}

#[cfg(windows)]
#[test]
fn windows_aionrs_unreviewed_install_and_launch_are_gated() {
    use acp_agent_registry::{
        builtin_agent_install_unavailable_reason, reviewed_agent_command, verify_windows_acp_launch,
        windows_acp_model_sources,
    };

    let reason = builtin_agent_install_unavailable_reason("aionrs").unwrap();
    assert_eq!(reason, "当前 Windows 架构暂无受审 ACP 托管制品");
    assert_eq!(reviewed_agent_command("aionrs").unwrap(), None);
    let spec = vw_acp::resolve_agent_spec("aionrs").unwrap();
    assert!(spec.command.is_empty());
    assert!(spec.args.is_empty());
    assert_eq!(windows_acp_model_sources("aionrs"), (false, false));
    for session_model in [false, true] {
        let error = verify_windows_acp_launch(
            "aionrs",
            env!("CARGO_BIN_EXE_aionrs-acp"),
            &[],
            session_model,
        )
        .unwrap_err();
        assert_eq!(error, reason);
    }
}
