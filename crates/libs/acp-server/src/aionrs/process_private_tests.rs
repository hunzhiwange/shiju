use super::private_directory_in;
use std::os::unix::fs::PermissionsExt;

#[test]
fn acp_linux_aionrs_state_and_snapshot_roots_are_created_private() {
    let parent = private_directory_in(None).unwrap();
    let home = private_directory_in(Some(parent.path())).unwrap();
    assert_eq!(parent.path().metadata().unwrap().permissions().mode() & 0o7777, 0o700);
    assert_eq!(home.path().metadata().unwrap().permissions().mode() & 0o7777, 0o700);
    assert_eq!(home.path().parent(), Some(parent.path()));
}

#[test]
fn acp_linux_aionrs_config_tree_contains_only_private_regular_entries() {
    let home = private_directory_in(None).unwrap();
    super::prepare_home_config(home.path()).unwrap();
    let mut pending = vec![home.path().to_owned()];
    let mut files = 0;
    while let Some(path) = pending.pop() {
        let metadata = path.symlink_metadata().unwrap();
        if metadata.is_dir() {
            assert_eq!(metadata.permissions().mode() & 0o7777, 0o700);
            pending.extend(std::fs::read_dir(path).unwrap().map(|p| p.unwrap().path()));
        } else {
            assert!(metadata.is_file());
            assert_eq!(metadata.permissions().mode() & 0o7777, 0o600);
            assert!(std::fs::read_to_string(path).unwrap().contains("auto_approve = false"));
            files += 1;
        }
    }
    assert_eq!(files, 4);
    // A second initialization cannot truncate or reuse a preexisting config.
    assert!(super::prepare_home_config(home.path()).is_err());
}

#[test]
fn acp_linux_aionrs_invalid_frame_never_echoes_supplier_payload() {
    let error = super::decode_frame(b"private-provider-payload is not JSON").unwrap_err();
    assert_eq!(super::super::failure::public_message(&error), "aionrs protocol failure: invalid_frame");
    let frame = super::decode_frame(br#"{"type":"stream_end","msg_id":"current"}"#).unwrap();
    assert_eq!(frame.kind, "stream_end");
}
