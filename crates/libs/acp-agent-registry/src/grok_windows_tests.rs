use super::*;
use config_runtime_paths::windows_private_dir::PrivateTempDir;

fn private_root() -> PrivateTempDir {
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    PrivateTempDir::new_in(&root, "shiju-acp-launch-").unwrap()
}

#[test]
fn windows_grok_spawn_gate_stays_closed_until_native_receipts() {
    assert_eq!(crate::windows_acp_model_sources("grok"), (false, false));
    assert!(verify("python.exe", &[], &HashMap::new()).is_err());
}

#[test]
fn windows_grok_spawn_material_refuses_wrong_scope_port_and_reference() {
    let root = private_root();
    let args = [
        "-I".to_owned(),
        root.path().join("grok-projection.py").display().to_string(),
        root.path().join("grok-model.toml").display().to_string(),
        "12345".to_owned(),
        "grok.exe".to_owned(),
        "agent".to_owned(),
        "stdio".to_owned(),
    ];
    assert_eq!(
        verify_material("python.exe", &args, &HashMap::new()).err().unwrap(),
        "Missing Windows Grok request identity"
    );
    for port in ["0", "-1", "65536", "0123", "123/path"] {
        let mut args = args.clone();
        args[3] = port.into();
        assert!(verify_material("python.exe", &args, &HashMap::new()).is_err());
    }
    let mut outside = args.clone();
    outside[2] = root.path().parent().unwrap().join("grok-model.toml").display().to_string();
    assert_eq!(
        verify_material("python.exe", &outside, &HashMap::new()).err().unwrap(),
        "Invalid Windows Grok request scope"
    );
    let env =
        [("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:not-an-identity".into())].into();
    assert!(verify_material("python.exe", &args, &env).is_err());
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn windows_grok_spawn_material_pins_scripts_and_rejects_changed_or_hardlinked_bytes() {
    let root = private_root();
    let path = root.path().join("grok-projection.py");
    let bytes = include_bytes!("../../../../patches/acp-model-source/grok/projection.py");
    let digest = hex::encode(Sha256::digest(bytes));
    std::fs::write(&path, bytes).unwrap();
    let mut files = Vec::new();
    checked_file(&path, &digest, &mut files).unwrap();
    assert!(std::fs::write(&path, b"changed").is_err());
    drop(files);
    let alias = root.path().join("alias.py");
    std::fs::hard_link(&path, &alias).unwrap();
    assert!(checked_file(&path, &digest, &mut Vec::new()).is_err());
    std::fs::remove_file(alias).unwrap();
    std::fs::write(&path, b"changed").unwrap();
    assert!(checked_file(&path, &digest, &mut Vec::new()).is_err());
}
