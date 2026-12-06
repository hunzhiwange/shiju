use super::{Message as ViewMessage, State as App};
use super::{WorkResourceMode, update as update_panel};
#[test]
fn workspace_toggle_hides_and_restores_the_selected_work_resource() {
    let mut app = crate::app_init::work_workspace();
    update_panel(&mut app, ViewMessage::WorkResourceModeSelected(WorkResourceMode::Browser));

    app.dragging_work_split = true;
    app.work_split_drag_anchor_x = Some(640.0);
    app.work_resource_fullscreen = true;
    app.work_resource_half_fullscreen = true;

    update_panel(&mut app, ViewMessage::ToggleWorkspacePanel);

    assert!(!app.resources_showing());
    assert_eq!(app.work_resource_mode, WorkResourceMode::Browser);
    assert!(!app.dragging_work_split);
    assert!(app.work_split_drag_anchor_x.is_none());
    assert!(!app.work_resource_fullscreen);
    assert!(!app.work_resource_half_fullscreen);

    update_panel(&mut app, ViewMessage::ToggleWorkspacePanel);

    assert!(app.resources_showing());
    assert_eq!(app.work_resource_mode, WorkResourceMode::Browser);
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
