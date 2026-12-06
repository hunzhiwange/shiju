use super::{App, Destination, Event, Message, Screen, ViewMessage, source_directory};
use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};
use desktop_task_board::work_views::WorkProjectTab;

#[test]
fn chat_can_switch_project_views_with_the_terminal_closed() {
    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let project = tempfile::tempdir_in(home.path()).unwrap();
    let path = project.path().to_str().unwrap();
    let (mut app, _) = App::new();
    app.register_window_ids(iced::window::Id::unique(), None);
    let _ = app.open_project(path.to_owned());
    app.terminal.set_visible(false);
    let chat_tab = app.navigation_tabs.active_tab_id.clone().unwrap();

    for (target, screen) in [
        (Destination::Git, Screen::GitWorkbench),
        (Destination::Workbench, Screen::CliWorkbench),
    ] {
        assert_eq!(source_directory(&app), Some(path));
        let _ =
            app.update(Message::WorkbenchProjects(Event::SwitchSurface(Screen::Project, target)));
        assert_eq!(app.navigation_tabs.screen, screen);
        let _ = app.update(Message::View(ViewMessage::TabSelected(chat_tab.clone())));
        assert_eq!(app.navigation_tabs.screen, Screen::Project);
    }
}

#[test]
fn task_pool_opens_the_chat_projects_tasks_and_keeps_the_chat_session() {
    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let previous = tempfile::tempdir_in(home.path()).unwrap();
    let current = tempfile::tempdir_in(home.path()).unwrap();
    let previous_path = previous.path().to_str().unwrap();
    let current_path = current.path().to_str().unwrap();
    let (mut app, _) = App::new();
    let _ = app.update(Message::TaskBoard(super::TaskBoardMessage::OpenWorkProjectTasks(
        previous_path.to_owned(),
    )));
    let _ = app.open_project(current_path.to_owned());
    app.session_state.active_session_id = Some("current-chat".into());
    app.select_terminal_project(previous_path.to_owned());
    app.terminal.set_visible(true);

    let _ = app.update(Message::WorkbenchProjects(Event::SwitchSurface(
        Screen::Project,
        Destination::TaskBoard,
    )));

    assert_eq!(app.navigation_tabs.screen, Screen::TaskBoard);
    assert_eq!(source_directory(&app), Some(current_path));
    assert_eq!(app.task_board.work_project.as_ref().unwrap().tab, WorkProjectTab::Tasks);
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("current-chat"));
}
