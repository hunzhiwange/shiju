use super::{Message as ViewMessage, State as App};
use super::{WorkResourceMode, update as update_panel};
#[test]
fn work_diff_and_tree_toggle_independently_and_hide_the_empty_panel() {
    let mut app = crate::app_init::work_workspace();
    assert_eq!(app.work_resource_mode, WorkResourceMode::WorkspaceFiles);

    update_panel(&mut app, ViewMessage::ToggleDiffPanel);
    assert!(!app.work_show_diff);
    assert!(app.work_show_file_manager);
    assert!(app.work_resources_visible);

    app.dragging_work_split = true;
    app.work_split_drag_anchor_x = Some(640.0);
    app.work_resource_fullscreen = true;
    app.work_resource_half_fullscreen = true;

    update_panel(&mut app, ViewMessage::FileManagerPanelVisible(false));

    assert!(!app.work_resources_visible);
    assert!(!app.dragging_work_split);
    assert!(app.work_split_drag_anchor_x.is_none());
    assert!(!app.work_resource_fullscreen);
    assert!(!app.work_resource_half_fullscreen);

    update_panel(&mut app, ViewMessage::WorkResourceModeSelected(WorkResourceMode::Browser));
    assert!(app.work_resources_visible);
    assert_eq!(app.work_resource_mode, WorkResourceMode::Browser);

    update_panel(&mut app, ViewMessage::ToggleDiffPanel);
    assert_eq!(app.work_resource_mode, WorkResourceMode::WorkspaceFiles);
    assert!(app.work_show_diff);
    assert!(!app.work_show_file_manager);

    update_panel(&mut app, ViewMessage::FileManagerPanelVisible(true));
    assert!(app.work_show_diff);
    assert!(app.work_show_file_manager);
}
#[test]
fn work_workspace_space_toggle_is_path_scoped() {
    let mut app = App::default();
    let first_path = "/workspace/project".to_string();
    let second_path = "/workspace/project-copy".to_string();

    update_panel(&mut app, ViewMessage::WorkSpaceToggled(first_path.clone()));
    assert!(app.work_expanded_spaces.contains(&first_path));
    assert!(!app.work_expanded_spaces.contains(&second_path));

    update_panel(&mut app, ViewMessage::WorkSpaceToggled(second_path.clone()));
    assert!(app.work_expanded_spaces.contains(&first_path));
    assert!(app.work_expanded_spaces.contains(&second_path));

    update_panel(&mut app, ViewMessage::WorkSpaceToggled(first_path.clone()));
    assert!(!app.work_expanded_spaces.contains(&first_path));
    assert!(app.work_expanded_spaces.contains(&second_path));
}
