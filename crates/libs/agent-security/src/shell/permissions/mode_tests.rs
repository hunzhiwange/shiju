use super::mode::PermissionMode;

#[test]
fn accept_edits_auto_allows_expected_commands() {
    assert!(PermissionMode::AcceptEdits.auto_allows_command("touch"));
    assert!(PermissionMode::AcceptEdits.auto_allows_command("mkdir"));
    assert!(!PermissionMode::AcceptEdits.auto_allows_command("git"));
}

#[test]
fn auto_accept_allows_everything() {
    assert!(PermissionMode::AutoAccept.auto_allows_command("anything"));
}

#[test]
fn normal_mode_does_not_auto_allow() {
    assert!(!PermissionMode::Normal.auto_allows_command("touch"));
}
