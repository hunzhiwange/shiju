use super::{matches_engine, verify_file};
use std::{
    fs::{self, Permissions},
    os::unix::fs::{PermissionsExt, symlink},
};

#[test]
fn acp_platform_codex_contract_verifies_native_artifact_bytes_and_path() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let executable = root.join("codex");
    let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    fs::write(&executable, b"abc").unwrap();
    fs::set_permissions(&executable, Permissions::from_mode(0o600)).unwrap();
    assert!(verify_file(&executable, expected, true).is_err());

    fs::set_permissions(&executable, Permissions::from_mode(0o700)).unwrap();
    verify_file(&executable, expected, true).unwrap();
    let redirected = root.join("redirected");
    symlink(&executable, &redirected).unwrap();
    assert!(verify_file(&redirected, expected, true).is_err());

    fs::write(&executable, b"changed").unwrap();
    assert!(verify_file(&executable, expected, true).is_err());
    fs::remove_file(&executable).unwrap();
    assert!(verify_file(&executable, expected, true).is_err());
}

#[test]
fn acp_linux_codex_engine_rejects_wrong_architecture_and_non_executables() {
    for (machine, other) in [(62_u16, 183_u16), (183, 62)] {
        let mut header = [0; 64];
        header[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        header[16] = 3;
        header[18..20].copy_from_slice(&machine.to_le_bytes());
        header[20] = 1;
        header[52] = 64;
        assert!(matches_engine(&header, machine));
        assert!(!matches_engine(&header, other));
        header[16] = 1;
        assert!(!matches_engine(&header, machine));
        header[16] = 2;
        header[5] = 2;
        assert!(!matches_engine(&header, machine));
    }
}

#[test]
fn acp_linux_install_contract_codex_selects_fixed_local_profile_without_host_permission_change() {
    assert!(!crate::linux_native_only("codex"));
    assert_eq!(
        crate::builtin_agent_install_supported("codex"),
        cfg!(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))
    );
    assert!(crate::manual_install_commands("codex").is_empty());
}

#[test]
fn acp_linux_install_contract_codex_rejects_invalid_owned_launch_and_preserves_external_cli() {
    use super::{LAUNCHER, REVISION, discover, supports_target, verify_launch};

    let temp = tempfile::tempdir().unwrap();
    let runtime = temp.path().join(REVISION);
    let command = runtime.join(LAUNCHER);
    assert!(discover(temp.path()).unwrap().is_none());
    assert!(verify_launch(temp.path(), &command, &[]).is_err());
    assert!(verify_launch(temp.path(), &command, &["login".into()]).is_err());
    assert!(
        verify_launch(temp.path(), &temp.path().join("native-codex-acp"), &["login".into()])
            .is_ok()
    );

    if supports_target() {
        fs::create_dir(&runtime).unwrap();
        fs::write(&command, b"corrupt").unwrap();
        assert!(discover(temp.path()).is_err());
        assert!(verify_launch(temp.path(), &command, &[]).is_err());
    }
}

#[test]
fn acp_linux_install_contract_codex_launcher_pins_engine_and_bridge() {
    if !super::supports_target() {
        return;
    }
    let script = super::launcher().unwrap();
    let arch = std::env::consts::ARCH;
    let package = if arch == "x86_64" { "x64" } else { "arm64" };
    assert!(script.contains(&format!(
        "@openai/codex-linux-{package}/vendor/{arch}-unknown-linux-musl/bin/codex"
    )));
    assert!(script.contains("@agentclientprotocol/codex-acp/dist/index.js"));
    assert!(script.contains("unset NODE_OPTIONS NODE_PATH"));
}
