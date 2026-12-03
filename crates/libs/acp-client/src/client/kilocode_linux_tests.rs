use super::{claim_stage, verify_config};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

#[test]
fn acp_linux_kilocode_stage_lease_is_exclusive() {
    let stage = tempfile::tempdir().unwrap();
    let lease = claim_stage(stage.path()).unwrap();
    assert!(claim_stage(stage.path()).is_err());
    drop(lease);
    assert!(claim_stage(stage.path()).is_ok());
}

#[test]
fn acp_linux_kilocode_config_rejects_links_permissions_and_extra_files() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path();
    let file = config.join("bound.json");
    let bootstrap = config.join("bootstrap.mjs");
    fs::write(
        &bootstrap,
        include_bytes!("../../../../../patches/acp-model-source/kilocode/linux-bound.js"),
    )
    .unwrap();
    fs::set_permissions(&bootstrap, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(verify_config(config).is_err());
    fs::write(&file, "{}").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(verify_config(config).is_ok());
    fs::write(&bootstrap, "unreviewed").unwrap();
    assert!(verify_config(config).is_err());
    fs::write(
        &bootstrap,
        include_bytes!("../../../../../patches/acp-model-source/kilocode/linux-bound.js"),
    )
    .unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(verify_config(config).is_err());
    fs::remove_file(&file).unwrap();
    let outside = tempfile::NamedTempFile::new().unwrap();
    symlink(outside.path(), &file).unwrap();
    assert!(verify_config(config).is_err());
    fs::remove_file(&file).unwrap();
    fs::write(&file, "{}").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(config.join("override.json"), "{}").unwrap();
    assert!(verify_config(config).is_err());
}

#[test]
fn acp_linux_kilocode_managed_config_cannot_bypass_its_supervisor() {
    let client = crate::AcpClient::new(
        "kilocode",
        crate::types::AcpAgentConfig {
            command: "kilocode".into(),
            args: vec!["acp".into(), "--pure".into()],
            env: std::collections::HashMap::from([(
                "VW_ACP_LAUNCH_REFERENCE".into(),
                "fixture".into(),
            )]),
        },
    );
    assert!(matches!(client.spawn_child(), Err(crate::error::AcpError::Initialize(message))
        if message.contains("restricted supervisor")));
}
