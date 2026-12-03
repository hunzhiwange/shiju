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
