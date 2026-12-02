use super::ensure_private_directory;

#[test]
fn windows_sigit_state_directory_reuses_private_dacl_and_rejects_file() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("acp-sigit-state");
    let session = state.join("fixture-session");

    ensure_private_directory(&state).unwrap();
    ensure_private_directory(&session).unwrap();
    std::fs::write(session.join("session.json"), b"fixture").unwrap();

    ensure_private_directory(&session).unwrap();
    assert_eq!(
        std::fs::read(session.join("session.json")).unwrap().as_slice(),
        b"fixture"
    );

    let occupied = state.join("occupied");
    std::fs::write(&occupied, b"keep").unwrap();
    assert!(ensure_private_directory(&occupied).is_err());
    assert_eq!(std::fs::read(&occupied).unwrap().as_slice(), b"keep");
}
