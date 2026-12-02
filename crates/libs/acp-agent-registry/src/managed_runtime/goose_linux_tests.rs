use super::*;
use std::os::unix::fs::symlink;

#[test]
fn acp_linux_goose_install_profile_keeps_managed_models_gated() {
    assert_eq!(PROFILE.install_supported(), Some(LINUX_GNU));
    assert!(matches!(PROFILE, Profile::Reviewed(profile) if profile.discover_host.is_none()));
    assert!(crate::managed_runtime::linux_native_only("goose"));
    let manifest = manifest().unwrap();
    let shared = super::super::contract("goose").unwrap();
    assert_eq!(manifest.version, shared.version);
    assert_eq!(
        manifest.targets.keys().map(String::as_str).collect::<Vec<_>>(),
        ["aarch64", "x86_64"]
    );
}

#[test]
fn acp_linux_goose_checks_executable_identity_architecture_and_permissions() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("goose");
    let mut elf = [0; 64];
    elf[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    elf[16] = 3;
    elf[18] = 62;
    fs::write(&path, elf).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let expected = hex::encode(Sha256::digest(elf));
    assert_eq!(verify(root.path(), "x86_64", &expected).unwrap(), path.canonicalize().unwrap());
    assert!(verify(root.path(), "aarch64", &expected).is_err());

    elf[63] = 1;
    fs::write(&path, elf).unwrap();
    assert!(verify(root.path(), "x86_64", &expected).is_err());
    elf[63] = 0;
    fs::write(&path, elf).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o720)).unwrap();
    assert!(verify(root.path(), "x86_64", &expected).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(verify(root.path(), "x86_64", &expected).is_err());

    let moved = path.with_file_name("renamed");
    fs::rename(&path, &moved).unwrap();
    fs::set_permissions(&moved, fs::Permissions::from_mode(0o700)).unwrap();
    symlink(&moved, &path).unwrap();
    assert!(verify(root.path(), "x86_64", &expected).is_err());
}

#[test]
fn acp_linux_goose_discovery_rejects_broken_owned_entries_and_keeps_external_cli_paths() {
    let root = tempfile::tempdir().unwrap();
    let managed = root.path().join(directory("v1.57.0", std::env::consts::ARCH));
    let command = managed.join("goose");
    let args = vec!["acp".into()];
    assert_eq!(discover(root.path()).unwrap(), None);
    assert!(verify_launch(root.path(), &root.path().join("custom/goose"), &args).is_ok());
    assert!(verify_launch(root.path(), &command, &["chat".into()]).is_err());
    assert!(verify_launch(root.path(), &command, &args).is_err());
    assert!(
        verify_launch(root.path(), &root.path().join("goose-v1.57.0-model-source-v2/goose"), &args)
            .is_err()
    );
    if LINUX_GNU {
        symlink(root.path(), managed).unwrap();
        assert!(discover(root.path()).is_err());
    }
}
