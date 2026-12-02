use super::{CliContract, LINUX_CLI_CONTRACT, cli_local_command};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

#[test]
fn acp_linux_vtcode_discovery_rejects_invalid_fixed_entries() {
    let contract: CliContract = serde_json::from_str(LINUX_CLI_CONTRACT).unwrap();
    let root = tempfile::tempdir().unwrap();
    assert!(cli_local_command(root.path()).unwrap().is_none());

    let directory = root.path().join(&contract.directory);
    let entry = directory.join(&contract.bin);
    let replacement = root.path().join("replacement");
    fs::create_dir(&directory).unwrap();
    fs::write(&replacement, b"unreviewed VT Code").unwrap();
    fs::set_permissions(&replacement, fs::Permissions::from_mode(0o700)).unwrap();

    symlink(&replacement, &entry).unwrap();
    assert_eq!(
        cli_local_command(root.path()).unwrap_err(),
        "VT Code Linux CLI must be a regular executable"
    );
    fs::remove_file(&entry).unwrap();
    fs::rename(&replacement, &entry).unwrap();
    assert_eq!(cli_local_command(root.path()).unwrap_err(), "VT Code Linux CLI checksum mismatch");
}
