use super::{Event, Kind, active, active_promoted, find, insert, open_usage, panel_owns, update};
use crate::app::message::ViewMessage;
use crate::app::message::view::panel::tabs;
use crate::app::state::{LayoutPreference, WorkResourceMode, WorkspaceMode};
use crate::app::{App, Screen};

fn project() -> App {
    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/one".into());
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.mobile_layout.select(LayoutPreference::Desktop);
    app
}

#[test]
fn usage_reuses_one_closable_tab_and_restores_the_fixed_selection() {
    let mut app = project();
    app.navigation_workspace.work_resource_mode = WorkResourceMode::Browser;
    let _ = open_usage(&mut app);
    let id = active(&app).expect("usage panel selection");
    let _ = open_usage(&mut app);
    assert_eq!(active(&app), Some(id));
    assert!(matches!(find(&app, id).map(|tab| &tab.kind), Some(Kind::Usage)));
    let _ = update(&mut app, Event::Close(id));
    assert!(find(&app, id).is_none());
    assert_eq!(app.navigation_workspace.work_resource_mode, WorkResourceMode::Browser);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn new_tab_keeps_each_terminal_and_reuses_the_project_usage_tab() {
    let mut app = project();
    let mut open = |event: fn(u64) -> Event| {
        let _ = update(&mut app, Event::New);
        let id = active(&app).expect("new resource tab");
        let _ = update(&mut app, event(id));
        id
    };
    let first_terminal = open(Event::OpenTerminal);
    let second_terminal = open(Event::OpenTerminal);
    let usage = open(Event::OpenUsage);
    let discarded = open(Event::OpenUsage);

    assert_ne!(first_terminal, second_terminal);
    for id in [first_terminal, second_terminal] {
        assert!(matches!(find(&app, id).map(|tab| &tab.kind), Some(Kind::Terminal(_))));
    }
    assert_eq!(active(&app), Some(usage));
    assert!(matches!(find(&app, usage).map(|tab| &tab.kind), Some(Kind::Usage)));
    assert!(find(&app, discarded).is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn bottom_terminal_toggles_independently_of_the_resource_terminal() {
    use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};
    use crate::app::{Message, cli_workbench, message::TerminalMessage, terminal};

    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let mut app = project();
    app.navigation_tabs.project_path = Some(home.path().to_string_lossy().into_owned());
    app.terminal.set_visible(false);
    let dock_group = terminal::dock_group(&app);
    let id = insert(&mut app, Kind::New(String::new()));
    let _ = app.update(super::message(Event::Select(id)));
    let _ = app.update(super::message(Event::OpenTerminal(id)));
    let (_, resource_group) = super::active_terminal(&app).expect("resource terminal selected");
    let resource_group = resource_group.expect("resource terminal group assigned");
    assert_ne!(dock_group, resource_group);
    assert!(!cli_workbench::terminal_dock_visible(&app));

    let toggle = Message::View(ViewMessage::ToggleTerminalPanel);
    let _ = app.update(toggle.clone());
    assert!(cli_workbench::terminal_dock_visible(&app));
    assert_eq!(app.terminal.active_group(), dock_group);
    let dock_id = app.terminal.active_id;
    let resource_panes = app.terminal.group_panes(resource_group).unwrap();
    assert_ne!(dock_id, resource_panes.grid.get(resource_panes.focused).unwrap().active_id);

    let _ = app.update(Message::TerminalGroup(
        resource_group,
        Box::new(Message::Terminal(TerminalMessage::GroupMenuOpen(resource_group, iced::Point::ORIGIN))),
    ));
    assert_eq!(app.terminal.active_group(), resource_group);
    let _ = app.update(toggle);
    assert!(!cli_workbench::terminal_dock_visible(&app));
    assert_eq!(super::active_terminal(&app), Some((id, Some(resource_group))));

    let _ = app.update(Message::View(ViewMessage::ToggleTerminalPanel));
    let _ = app.update(super::message(Event::Close(id)));
    assert!(cli_workbench::terminal_dock_visible(&app));
    assert_eq!(app.terminal.active_group(), dock_group);
    assert_eq!(app.terminal.active_id, dock_id);
}

#[test]
fn panel_bulk_close_leaves_promoted_and_other_projects_tabs_alone() {
    use desktop_navigation::panel::tabs::TabCloseScope;

    let mut app = project();
    app.navigation_workspace.work_resource_mode = WorkResourceMode::Overview;
    app.navigation_tabs.project_path = Some("/workspace/two".into());
    let other = insert(&mut app, Kind::New(String::new()));
    app.navigation_tabs.project_path = Some("/workspace/one".into());
    let left = insert(&mut app, Kind::New(String::new()));
    let promoted = insert(&mut app, Kind::New(String::new()));
    super::find_mut(&mut app, promoted).unwrap().promoted = true;
    let anchor = insert(&mut app, Kind::New(String::new()));
    let right = insert(&mut app, Kind::New(String::new()));
    let _ = update(&mut app, Event::Select(right));

    let _ = update(&mut app, Event::CloseTabs(anchor, TabCloseScope::Left));
    assert!(find(&app, left).is_none());
    assert_eq!(active(&app), Some(right));

    let _ = update(&mut app, Event::CloseTabs(anchor, TabCloseScope::Right));
    assert!(find(&app, right).is_none());
    assert_eq!(active(&app), Some(anchor));

    let _ = update(&mut app, Event::CloseTabs(anchor, TabCloseScope::All));
    assert_eq!(app.navigation_workspace.work_resource_mode, WorkResourceMode::Overview);
    assert!(find(&app, anchor).is_none());
    assert!(find(&app, promoted).is_some());
    assert!(find(&app, other).is_some());
}

#[test]
fn promoted_tab_moves_between_surfaces_without_losing_content() {
    let mut app = project();
    let id = insert(&mut app, Kind::New("https://example.com".into()));
    let _ = update(&mut app, Event::Select(id));
    assert_eq!(active(&app), Some(id));

    let _ = update(&mut app, Event::Promote(id));
    assert_eq!(active_promoted(&app), Some(id));
    assert!(!panel_owns(&app, id));

    let _ = tabs::update(&mut app, ViewMessage::MoveResourceTabToPanel(id));
    assert_eq!(active_promoted(&app), None);
    assert_eq!(active(&app), Some(id));
    assert!(matches!(
        find(&app, id).map(|tab| &tab.kind),
        Some(Kind::New(address)) if address == "https://example.com"
    ));

    app.navigation_tabs.project_path = Some("/workspace/two".into());
    assert!(!panel_owns(&app, id));
}
