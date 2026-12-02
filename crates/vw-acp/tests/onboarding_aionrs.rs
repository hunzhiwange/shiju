//! Contract checks; external protocol acceptance must also be run before release.
use std::process::Command;

#[test]
fn acp_onboarding_aionrs_registry_contract() {
    let spec = vw_acp::resolve_agent_spec("aionrs").unwrap();
    assert_eq!(spec.display_name, "aionrs");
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
