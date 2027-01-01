use super::*;
use crate::app::config::desktop_test_gateway::temp_home;
use crate::app::state::WorkspaceMode;
use crate::app::workbench_projects::{self, Event as PickerEvent};

#[test]
fn workspace_picker_ignores_parent_directories_unless_searching_by_path() {
    let (_lock, _home, _guard) = temp_home();
    let mut app = App::new().0;
    let alpha = "/Users/example/code/alpha";
    let beta = "/Users/example/code/box";
    let gamma = "/Users/example/code/gamma";
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some(alpha.to_owned());
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.navigation_panels.show_settings = true;
    app.workspace_state.recent_projects = [alpha, beta, gamma].map(str::to_owned).to_vec();
    app.workspace_state.recent_projects_edits = ["Alpha", "Beta", "Xray"].map(str::to_owned).to_vec();
    let list = ProjectList::WorkspacePicker;
    let picker = |msg| Message::WorkbenchProjects(Box::new(msg));
    let _ = app.update(picker(PickerEvent::WorkspacePickerChanged(true)));
    let _ = app.update(picker(PickerEvent::SearchOpened(list)));
    let _ = app.update(picker(PickerEvent::SearchChanged(list, "x".into())));
    assert_eq!(project_paths(&app, list, true), [beta, gamma]);
    let _ = app.update(picker(PickerEvent::SearchChanged(list, "code/al".into())));
    assert_eq!(project_paths(&app, list, true), [alpha]);
    let _ = app.update(picker(PickerEvent::SearchChanged(list, String::new())));
    assert_eq!(project_paths(&app, list, true), [alpha, beta, gamma]);
}

#[test]
fn workspace_picker_pin_and_drag_order_follow_the_project_into_code_mode() {
    let (_lock, home, _guard) = temp_home();
    let alpha = home.path().join("alpha");
    let beta = home.path().join("beta");
    let gamma = home.path().join("gamma");
    for path in [&alpha, &beta, &gamma] {
        std::fs::create_dir(path).unwrap();
    }
    let [alpha, beta, gamma] = [&alpha, &beta, &gamma].map(|path| path.to_str().unwrap());

    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some(alpha.to_owned());
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.navigation_panels.show_settings = true;
    app.workspace_state.recent_projects = [alpha, beta, gamma].map(str::to_owned).to_vec();

    let scope = preferences_scope(&gateway_client_endpoint());
    app.project_order.scope = Some(scope.clone());
    app.project_order.orders.insert(scope, ProjectOrder::default());
    let list = ProjectList::WorkspacePicker;
    let picker = |event| Message::WorkbenchProjects(Box::new(event));

    let _ = app.update(picker(PickerEvent::WorkspacePickerChanged(true)));
    assert!(list.is_visible(&app));
    let _ = app.update(picker(PickerEvent::OpenMenu(list, None, gamma.to_owned(), Point::ORIGIN)));
    let _ = app.update(picker(PickerEvent::TogglePin));
    assert!(app.project_order.order().unwrap().is_pinned(gamma));

    let _ =
        app.update(Message::ProjectOrdering(Box::new(Event::Drag(list, DragEvent::Start(beta.to_owned())))));
    let _ =
        app.update(Message::ProjectOrdering(Box::new(Event::Drag(list, DragEvent::Hover(alpha.to_owned())))));
    let _ = app.update(Message::ProjectOrdering(Box::new(Event::FinishDrag(DragEvent::Drop))));
    assert_eq!(project_paths(&app, list, true), [gamma, beta, alpha]);

    let _ = app.update(picker(PickerEvent::SearchOpened(list)));
    let _ = app.update(picker(PickerEvent::SearchChanged(list, "beta".to_owned())));
    assert_eq!(project_paths(&app, list, true), [beta]);
    app.navigation_mode.workspace_mode = WorkspaceMode::Code;
    workbench_projects::close_hidden_pickers(&mut app);
    assert!(!list.is_visible(&app));
    assert!(app.workbench_projects.search(list).is_none());

    let _ = app.update(picker(PickerEvent::WorkspacePickerChanged(true)));
    assert_eq!(project_paths(&app, list, true), [gamma, beta, alpha]);
    let _ = app.update(picker(PickerEvent::WorkspaceProjectSelected(beta.to_owned())));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(beta));
    assert_eq!(app.navigation_mode.workspace_mode, WorkspaceMode::Code);
    assert!(!list.is_visible(&app));
}
