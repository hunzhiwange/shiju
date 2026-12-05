use super::*;
#[test]
fn workspace_resource_mode_defaults_to_workspace_files() {
    assert_eq!(WorkResourceMode::default(), WorkResourceMode::WorkspaceFiles);
}
