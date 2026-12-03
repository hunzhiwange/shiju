use super::*;
use config_runtime_paths::windows_private_dir::{PrivateTempDir, open_credential_file};

#[test]
fn windows_vibe_history_is_private_stable_and_session_scoped() {
    let temp = PrivateTempDir::new_in(&std::env::temp_dir(), "vibe-state-test-").unwrap();
    let reference = format!("vw-session-model:{}", "a".repeat(64));
    let path = history(temp.path(), &reference).unwrap();
    let transcript = path.join("native.json");
    std::fs::write(&transcript, b"native-history").unwrap();
    assert!(open_credential_file(&transcript, false).is_ok());
    assert_eq!(history(temp.path(), &reference).unwrap(), path);
    assert_eq!(std::fs::read(&transcript).unwrap(), b"native-history");
    assert_ne!(
        history(temp.path(), &format!("vw-session-model:{}", "b".repeat(64))).unwrap(),
        path
    );
    assert!(history(temp.path(), "vw-session-model:../escape").is_err());
}

#[test]
fn windows_vibe_history_does_not_repair_inherited_permissions() {
    let temp = PrivateTempDir::new_in(&std::env::temp_dir(), "vibe-state-test-").unwrap();
    // Inheriting a private parent's ACL is not a protected state-directory DACL.
    std::fs::create_dir(temp.path().join("acp-vibe-state")).unwrap();
    assert!(history(temp.path(), &format!("vw-session-model:{}", "a".repeat(64))).is_err());
}
