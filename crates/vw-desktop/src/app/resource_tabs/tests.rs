use super::{Event, Kind, active, active_promoted, find, insert, open_usage, panel_owns, update};
use crate::app::message::ViewMessage;
use crate::app::message::view::panel::tabs;
use crate::app::state::{LayoutPreference, WorkResourceMode, WorkspaceMode};
use crate::app::{App, Screen};

pub(super) fn project() -> App {
    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/one".into());
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.mobile_layout.select(LayoutPreference::Desktop);
    app
}

#[test]
fn new_main_tabs_keep_independent_drafts_and_only_replace_the_source() {
    use crate::app::Message;
    use desktop_apps_ui::apps_tiles::Event as Action;

    let mut app = App::new().0;
    let _ = app.update(Message::View(ViewMessage::OpenProjects));
    let _ = app.update(super::message(Event::NewMain));
    let first = active_promoted(&app).unwrap();
    let _ = app.update(super::message(Event::AddressChanged(first, "knowledge".into())));
    let _ = app.update(super::message(Event::NewMain));
    let second = active_promoted(&app).unwrap();
    assert_ne!(first, second);
    assert!(matches!(&find(&app, second).unwrap().kind, Kind::New(value) if value.is_empty()));
    assert!(!super::has_panel_tabs(&app));
    let _ = app.update(super::message(Event::Launch(first, Action::OpenKnowledge)));
    assert_eq!(active_promoted(&app), Some(second));
    let _ = app.update(Message::View(ViewMessage::TabSelected(tabs::work_resource_tab_id(first))));
    assert!(matches!(&find(&app, first).unwrap().kind, Kind::New(value) if value == "knowledge"));
    let _ = app.update(super::message(Event::Launch(first, Action::OpenKnowledge)));
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);
    assert!(find(&app, first).is_none());
    let ids: Vec<_> = app.navigation_tabs.open_tabs.iter().map(|tab| tab.id.as_str()).collect();
    assert_eq!(ids, ["home", "projects", "knowledge", tabs::work_resource_tab_id(second).as_str()]);
    let _ = app.update(Message::View(ViewMessage::TabSelected(tabs::work_resource_tab_id(second))));
    let _ = app.update(super::message(Event::Launch(second, Action::OpenKnowledge)));
    assert_eq!(app.navigation_tabs.open_tabs.len(), 3);
    assert!(app.resource_tabs.tabs.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn main_launcher_reuses_project_actions_without_mutating_the_panel() {
    let mut app = project();
    let _ = update(&mut app, Event::New);
    let panel = active(&app).unwrap();
    app.resource_tabs.dirty_projects.clear();
    let _ = update(&mut app, Event::NewMain);
    let terminal = active_promoted(&app).unwrap();
    assert!(app.resource_tabs.dirty_projects.is_empty());
    let _ = update(&mut app, Event::OpenTerminal(terminal));
    assert!(matches!(find(&app, terminal).unwrap().kind, Kind::Terminal(_)));
    let _ = update(&mut app, Event::NewMain);
    let usage = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::OpenUsage(usage));
    assert!(matches!(find(&app, usage).unwrap().kind, Kind::Usage));
    let _ = update(&mut app, Event::NewMain);
    let file = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::OpenFile(file));
    assert_eq!(app.search.file_target, Some(desktop_search::FileTarget::NewTab(file)));
    let _ = tabs::update(&mut app, ViewMessage::TabClosed(tabs::work_resource_tab_id(file)));
    assert!(app.search.file_target.is_none());
    assert_eq!(super::panel_tabs(&app).map(|tab| tab.id).collect::<Vec<_>>(), [panel]);
    assert_eq!(app.navigation_workspace.work_resource_mode, WorkResourceMode::Dynamic(panel));
}

#[test]
fn launcher_bookmark_actions_close_the_menu_without_consuming_the_tab() {
    use desktop_apps_ui::apps_tiles::Event as Action;

    let mut app = App::new().0;
    let _ = update(&mut app, Event::NewMain);
    let id = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::AppMenu(id, 0, iced::Point::ORIGIN));
    assert!(super::menu_open(&app));
    let _ = update(&mut app, Event::DismissMenu);
    assert!(!super::menu_open(&app));
    let _ = update(&mut app, Event::Launch(id, Action::ToggleWebLinksMenu));
    assert!(app.web_navigation.show_web_links_menu);
    assert_eq!(active_promoted(&app), Some(id));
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
fn file_picker_replaces_the_launcher_and_reuses_open_file_tabs() {
    use crate::app::message::SearchMessage;
    use crate::app::{Message, components::search_panel};

    let mut app = project();
    app.set_file_index("/workspace/one", vec!["src/first.rs".into(), "tests/second.rs".into()]);
    app.workspace_state.recent_projects.push("/workspace/first".into());
    app.navigation_workspace.work_resource_mode = WorkResourceMode::WorkspaceFiles;

    let _ = app.update(super::message(Event::New));
    let first = active(&app).expect("file launcher tab");
    let _ = app.update(super::message(Event::OpenFile(first)));
    let _ = app.update(Message::Search(SearchMessage::InputChanged("first".into())));
    assert_eq!(search_panel::data(&app).result_count(), 1);
    let _ = app.update(Message::Search(SearchMessage::SelectFile("src/first.rs".into())));
    assert_eq!(active(&app), Some(first));
    assert_eq!(super::title(&app, first), "first.rs");

    let _ = app.update(Message::Search(SearchMessage::Open));
    let _ = app.update(Message::Search(SearchMessage::SelectFile("tests/second.rs".into())));
    let second = active(&app).expect("second file tab");
    assert_ne!(first, second);
    assert_eq!(super::title(&app, second), "second.rs");

    let _ = app.update(super::message(Event::New));
    let launcher = active(&app).expect("second launcher tab");
    let _ = app.update(super::message(Event::OpenFile(launcher)));
    let _ = app.update(Message::Search(SearchMessage::SelectFile("/workspace/one/src/first.rs".into())));
    assert_eq!(active(&app), Some(first));
    assert!(find(&app, launcher).is_none());
    assert_eq!(super::panel_tabs(&app).count(), 2);

    let _ = app.update(super::message(Event::Close(first)));
    assert_eq!(active(&app), Some(second));
    let _ = app.update(super::message(Event::Close(second)));
    assert_eq!(app.navigation_workspace.work_resource_mode, WorkResourceMode::WorkspaceFiles);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn file_resource_uses_the_shared_editor_and_keeps_unsaved_edits_when_opened_standalone() {
    use crate::app::message::preview::{PreviewMessage, tab};
    use crate::app::Message;

    let mut app = project();
    let path = "/workspace/one/notes.txt";
    app.navigation_tabs.active_preview_path = Some("workspace-selection.txt".into());
    let _ = super::open_file(&mut app, path.into(), None);
    let editor_id = tab::active_document(&app).expect("resource editor").scroll_id.clone();
    let _ = app.update(Message::PreviewIoFinished {
        project_path: None,
        load_tab_id: Some(editor_id.clone()),
        message: PreviewMessage::OpenLoaded {
            path: path.into(),
            content: "hello".into(),
            truncated: false,
        },
    });
    let _ = app.update(Message::Preview(PreviewMessage::EditorEvent(
        iced_code_editor::Message::Paste("updated ".into()),
    )));
    let editor = tab::active_document(&app).expect("edited resource");
    assert!(editor.is_dirty);
    let content = editor.editor.content();
    assert!(content.contains("updated "));
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("workspace-selection.txt"));

    let _ = app.update(Message::Preview(PreviewMessage::OpenStandalone));
    assert_eq!(app.navigation_tabs.screen, Screen::Preview);
    let editor = tab::active_document(&app).expect("standalone editor");
    assert_eq!(editor.scroll_id, editor_id);
    assert!(editor.is_dirty);
    assert_eq!(editor.editor.content(), content);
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

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn resource_terminal_groups_can_be_created_selected_and_closed_independently() {
    use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};
    use crate::app::{Message, message::TerminalMessage, terminal};
    use desktop_terminal::message::TabCloseScope;

    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let mut app = project();
    app.navigation_tabs.project_path = Some(home.path().to_string_lossy().into_owned());
    app.terminal.set_visible(false);
    let dock = terminal::dock_group(&app);
    let open = |app: &mut App| {
        let _ = app.update(super::message(Event::New));
        let tab = active(app).expect("terminal launcher");
        let _ = app.update(super::message(Event::OpenTerminal(tab)));
        (tab, app.terminal.resource_group().expect("resource terminal group"))
    };
    let send = |app: &mut App, message| {
        let group = app.terminal.resource_group().expect("resource terminal group");
        let _ = app.update(Message::TerminalGroup(group, Box::new(Message::Terminal(message))));
    };

    let (tab, first) = open(&mut app);
    send(&mut app, TerminalMessage::NewGroup);
    let second = app.terminal.resource_group().unwrap();
    assert_eq!(super::active_terminal(&app), Some((tab, Some(second))));
    assert_eq!(app.terminal.group_ids_for_resource(Some(tab)).collect::<Vec<_>>(), [first, second]);

    let (other_tab, other_group) = open(&mut app);
    let _ = app.update(super::message(Event::Select(tab)));
    assert_eq!(app.terminal.resource_group(), Some(second));
    send(&mut app, TerminalMessage::MoveGroup(first, second));
    send(&mut app, TerminalMessage::MoveGroup(second, other_group));
    send(&mut app, TerminalMessage::MoveGroup(dock, first));
    assert_eq!(app.terminal.group_ids_for_resource(Some(tab)).collect::<Vec<_>>(), [second, first]);
    assert_eq!(super::active_terminal(&app), Some((tab, Some(second))));
    send(&mut app, TerminalMessage::SelectGroup(other_group));
    assert_eq!(app.terminal.resource_group(), Some(second));
    send(&mut app, TerminalMessage::SelectGroup(first));
    assert_eq!(super::active_terminal(&app), Some((tab, Some(first))));
    assert_eq!(app.terminal.active_group(), first);

    send(&mut app, TerminalMessage::CloseGroup(first));
    assert!(app.terminal.group_panes(first).is_none());
    assert_eq!(super::active_terminal(&app), Some((tab, Some(second))));
    send(&mut app, TerminalMessage::NewGroup);
    let third = app.terminal.resource_group().unwrap();
    send(&mut app, TerminalMessage::CloseGroups(third, TabCloseScope::All));
    let replacement = app.terminal.resource_group().unwrap();
    assert!(app.terminal.group_panes(second).is_none());
    assert!(app.terminal.group_panes(third).is_none());
    assert_eq!(app.terminal.group_ids_for_resource(Some(tab)).collect::<Vec<_>>(), [replacement]);
    assert_eq!(app.terminal.group_ids_for_resource(Some(other_tab)).collect::<Vec<_>>(), [other_group]);
    assert_eq!(app.terminal.group_ids_for_resource(None).collect::<Vec<_>>(), [dock]);

    let _ = app.update(super::message(Event::Close(tab)));
    assert_eq!(super::active_terminal(&app), Some((other_tab, Some(other_group))));
    assert_eq!(app.terminal.group_ids_for_resource(None).collect::<Vec<_>>(), [dock, replacement]);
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
