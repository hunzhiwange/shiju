use super::handle;
use crate::app::App;
use crate::app::message::project::ProjectMessage;

#[test]
fn test_module_is_wired() {
    let module = module_path!();

    assert!(module.ends_with("session_tests"));
}

#[test]
fn handle_returns_none_for_non_session_message() {
    let (mut app, _task) = App::new();

    let task = handle(&mut app, ProjectMessage::ProjectPathChanged("/tmp/project".to_string()));

    assert!(task.is_none());
}

#[test]
fn handle_dispatches_recent_overlay_close_to_open_module() {
    let (mut app, _task) = App::new();
    app.workspace_state.hovered_recent_project = Some("/tmp/project".to_string());
    app.workspace_state.session_menu_id = Some("session-1".to_string());
    app.workspace_state.project_tools_menu_path = Some("/tmp/other".to_string());

    let task = handle(&mut app, ProjectMessage::RecentOverlayClosed);

    assert!(task.is_some());
    assert!(app.workspace_state.hovered_recent_project.is_none());
    assert!(app.workspace_state.session_menu_id.is_none());
    assert!(app.workspace_state.project_tools_menu_path.is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hovered_code_sidebar_survives_its_project_popups() {
    use crate::app::state::WorkspaceMode;
    use crate::app::workbench_projects::{self, Event};
    use crate::app::{Message, Screen};

    let (mut app, _) = App::new();
    let path = "/tmp/project".to_string();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some(path.clone());
    app.navigation_mode.workspace_mode = WorkspaceMode::Code;
    app.navigation_panels.show_settings = false;
    app.workspace_state.hovered_recent_project = Some(path.clone());

    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::WorkspacePickerChanged(true))));
    let _ = handle(&mut app, ProjectMessage::RecentOverlayClosed);
    assert!(workbench_projects::workspace_picker_open_at(&app, false));
    assert_eq!(app.workspace_state.hovered_recent_project.as_ref(), Some(&path));

    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::WorkspacePickerChanged(false))));
    let _ = handle(&mut app, ProjectMessage::ProjectToolsMenuToggled(path.clone()));
    let _ = handle(&mut app, ProjectMessage::RecentOverlayClosed);
    assert_eq!(app.workspace_state.project_tools_menu_path.as_ref(), Some(&path));
    assert_eq!(app.workspace_state.hovered_recent_project.as_ref(), Some(&path));

    let _ = handle(&mut app, ProjectMessage::ProjectToolsMenuClosed);
    let _ = handle(&mut app, ProjectMessage::RecentOverlayClosed);
    assert!(app.workspace_state.hovered_recent_project.is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn rail_picker_shares_project_search_without_opening_the_title_dropdown() {
    use crate::app::project_order::ProjectList;
    use crate::app::workbench_projects::{self, Event};
    use crate::app::Message;

    let (mut app, _) = App::new();
    let list = ProjectList::WorkspacePicker;
    let _ = handle(&mut app, ProjectMessage::CodeProjectsMenuChanged(true));
    assert!(workbench_projects::workspace_picker_open(&app));
    assert!(!workbench_projects::workspace_picker_open_at(&app, false));
    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::SearchOpened(list))));
    assert!(app.workbench_projects.search(list).is_some());

    let _ = handle(&mut app, ProjectMessage::CodeProjectsMenuChanged(false));
    assert!(!workbench_projects::workspace_picker_open(&app));
    assert!(app.workbench_projects.search(list).is_none());
}

#[test]
fn handle_dispatches_project_tools_toggle_to_edit_module() {
    let (mut app, _task) = App::new();
    let path = "/tmp/project".to_string();

    let task = handle(&mut app, ProjectMessage::ProjectToolsMenuToggled(path.clone()));

    assert!(task.is_some());
    assert_eq!(app.workspace_state.project_tools_menu_path, Some(path));
}

#[test]
fn handle_dispatches_project_create_session_picker_close_to_worktree_module() {
    let (mut app, _task) = App::new();
    app.workspace_state.new_session_picker_project = Some("/tmp/project".to_string());

    let _task = handle(&mut app, ProjectMessage::ProjectCreateSessionPickerClose)
        .expect("close picker should be handled");

    assert!(app.workspace_state.new_session_picker_project.is_none());
}

#[test]
fn handle_dispatches_session_right_click_to_lifecycle_module() {
    let (mut app, _task) = App::new();

    let task =
        handle(&mut app, ProjectMessage::SessionRightClicked("session-1".to_string(), 12.5, 24.0));

    assert!(task.is_some());
    assert_eq!(app.workspace_state.session_menu_id.as_deref(), Some("session-1"));
    assert_eq!(app.workspace_state.session_menu_anchor, Some(iced::Point::new(12.5, 24.0)));
}
