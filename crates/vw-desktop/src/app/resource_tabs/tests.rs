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
fn home_search_only_creates_a_tab_when_a_result_needs_one() {
    use desktop_apps_ui::apps_tiles::Event as Action;

    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Home;
    let count = app.navigation_tabs.open_tabs.len();
    let _ = update(&mut app, Event::HomeSearch(true));
    let id = app.main_tabs.home_search.as_ref().unwrap().id;
    let _ = update(&mut app, Event::AddressChanged(id, "usage".into()));
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    assert_eq!(app.navigation_tabs.open_tabs.len(), count);
    assert!(find(&app, id).is_none());
    let _ = update(&mut app, Event::HomeSearch(false));
    let _ = update(&mut app, Event::HomeSearch(true));
    let search = app.main_tabs.home_search.as_ref().unwrap();
    assert!(search.query.is_empty());
    let next = search.id;
    let _ = update(&mut app, Event::OpenUsage(id));
    assert!(super::menu_open(&app));
    let _ = update(&mut app, Event::Launch(next, Action::OpenKnowledge));
    assert!(app.main_tabs.home_search.is_none());
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);
    assert!(find(&app, next).is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn home_search_opens_a_normalized_address_in_a_main_browser_tab() {
    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Home;
    let _ = update(&mut app, Event::HomeSearch(true));
    let id = app.main_tabs.home_search.as_ref().unwrap().id;
    let _ = update(&mut app, Event::AddressChanged(id, "example.com/docs".into()));
    let _ = update(&mut app, Event::OpenAddress(id));
    assert!(app.main_tabs.home_search.is_none());
    assert_eq!(active_promoted(&app), Some(id));
    assert_eq!(super::dynamic_browser(&app, id).unwrap().state.address, "https://example.com/docs");
}

#[test]
fn project_picker_opens_the_chosen_project_and_reuses_its_tab() {
    let mut app = App::new().0;
    let path = "/workspace/selected";
    app.workspace_state.recent_projects = vec!["/workspace/other".into(), path.into()];
    for _ in 0..2 {
        let _ = update(&mut app, Event::NewMain);
        let launcher = active_promoted(&app).unwrap();
        let _ = update(&mut app, Event::ShowProjects(launcher));
        let _ = update(&mut app, Event::ProjectQuery(launcher, "selected".into()));
        assert!(super::menu_open(&app));
        assert_eq!(app.resource_tabs.project_query, "selected");
        let _ = update(&mut app, Event::OpenProject(launcher, path.into()));
        assert!(!super::menu_open(&app));
        assert!(find(&app, launcher).is_none());
        assert_eq!(app.navigation_tabs.screen, Screen::Project);
        assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(path));
        assert_eq!(app.navigation_tabs.open_project_paths().collect::<Vec<_>>(), [path]);
    }
}

#[test]
fn chat_tabs_keep_separate_drafts_and_restore_the_project_composer() {
    use iced::widget::text_editor::Content;

    let mut app = project();
    let _ = app.navigation_tabs.begin_project("/workspace/one");
    let project = app.navigation_tabs.active_tab_id.clone().unwrap();
    app.current_session_runtime_mut().input_editor = Content::with_text("project draft");
    app.session_state.files = vec!["project.txt".into()];
    let mut chats = Vec::new();
    for draft in ["first", "second"] {
        let _ = update(&mut app, Event::NewMain);
        let id = active_promoted(&app).unwrap();
        let _ = update(&mut app, Event::OpenChat(id));
        assert_eq!(app.main_tabs.active_chat, Some(id));
        assert!(app.current_session_runtime().input_editor.text().is_empty());
        assert!(app.session_state.files.is_empty());
        assert!(!super::can_demote(&app, id));
        app.current_session_runtime_mut().input_editor = Content::with_text(draft);
        app.session_state.files = vec![format!("{draft}.txt")];
        chats.push(tabs::work_resource_tab_id(id));
    }
    for (tab, draft, file) in [
        (chats[0].clone(), "first", "first.txt"),
        (project, "project draft", "project.txt"),
        (chats[1].clone(), "second", "second.txt"),
    ] {
        let _ = tabs::update(&mut app, ViewMessage::TabSelected(tab));
        assert_eq!(app.current_session_runtime().input_editor.text(), draft);
        assert_eq!(app.session_state.files, [file]);
    }
}

#[test]
fn chat_sessions_do_not_replace_the_original_project_session() {
    let mut app = project();
    let _ = app.navigation_tabs.begin_project("/workspace/one");
    let project = app.navigation_tabs.active_tab_id.clone().unwrap();
    app.session_state.active_session_id = Some("original".into());
    let _ = update(&mut app, Event::NewMain);
    let id = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::OpenChat(id));
    assert!(app.session_state.active_session_id.is_none());
    app.session_state.active_session_id = Some("standalone".into());
    let _ = update(&mut app, Event::NewMain);
    let _ = tabs::update(&mut app, ViewMessage::TabSelected(tabs::work_resource_tab_id(id)));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("standalone"));
    assert_eq!(app.session_state.parked_project_tab_sessions["/workspace/one"], "original");
    let _ = tabs::update(&mut app, ViewMessage::TabSelected(project));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("original"));
}

#[test]
fn resolved_chat_workspace_targets_only_the_current_launcher() {
    let mut app = App::new().0;
    let _ = update(&mut app, Event::NewMain);
    let id = active_promoted(&app).unwrap();
    let user = app.session_state.gateway_user_generation;
    let generation = app.session_state.session_view_cache.navigation_generation;
    let path = "/gateway/default";
    let resolved = |user, generation| {
        Event::ChatWorkspaceResolved(id, user, generation, Ok(path.into()))
    };
    let _ = update(&mut app, resolved(user.wrapping_add(1), generation));
    let _ = update(&mut app, resolved(user, generation.wrapping_add(1)));
    assert_eq!(super::active_launcher(&app), Some(id));
    let _ = update(&mut app, resolved(user, generation));
    assert_eq!(app.main_tabs.active_chat, Some(id));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(path));
    assert_eq!(app.navigation_tabs.open_project_paths().count(), 0);
    assert_eq!(app.current_session_runtime().draft.unwrap().directory, path);
}

#[test]
fn new_main_tabs_keep_independent_drafts_and_only_replace_the_source() {
    use crate::app::Message;
    use desktop_apps_ui::apps_tiles::Event as Action;

    let mut app = App::new().0;
    let _ = app.update(Message::View(Box::new(ViewMessage::OpenProjects)));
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
    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(tabs::work_resource_tab_id(first)))));
    assert!(matches!(&find(&app, first).unwrap().kind, Kind::New(value) if value == "knowledge"));
    let _ = app.update(super::message(Event::Launch(first, Action::OpenKnowledge)));
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);
    assert!(find(&app, first).is_none());
    let ids: Vec<_> = app.navigation_tabs.open_tabs.iter().map(|tab| tab.id.as_str()).collect();
    assert_eq!(ids, ["home", "projects", "knowledge", tabs::work_resource_tab_id(second).as_str()]);
    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(tabs::work_resource_tab_id(second)))));
    let _ = app.update(super::message(Event::Launch(second, Action::OpenKnowledge)));
    assert_eq!(app.navigation_tabs.open_tabs.len(), 3);
    assert!(app.resource_tabs.tabs.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn terminal_without_project_binds_only_the_current_workspace_response() {
    let mut app = App::new().0;
    let _ = update(&mut app, Event::NewMain);
    let id = active_promoted(&app).unwrap();
    let user = app.session_state.gateway_user_generation;
    let generation = app.session_state.session_view_cache.navigation_generation;
    let path = std::env::temp_dir().to_str().unwrap().to_owned();
    let resolved = |user, generation| {
        Event::TerminalWorkspaceResolved(id, user, generation, Ok(path.clone()))
    };
    let _ = update(&mut app, resolved(user.wrapping_add(1), generation));
    let _ = update(&mut app, resolved(user, generation.wrapping_add(1)));
    assert_eq!(super::active_launcher(&app), Some(id));
    let _ = update(&mut app, resolved(user, generation));
    let tab = find(&app, id).unwrap();
    assert!(matches!(tab.kind, Kind::Terminal(_)));
    assert_eq!(tab.project.as_deref(), Some(path.as_str()));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(path.as_str()));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn main_launcher_reuses_project_actions_without_mutating_the_panel() {
    use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};

    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let mut app = project();
    app.navigation_tabs.project_path = Some(home.path().to_string_lossy().into_owned());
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

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn panel_launcher_handles_bookmarks_and_apps_only_for_the_selected_tab() {
    use desktop_apps_ui::apps_tiles::Event as Action;

    let mut app = project();
    let _ = update(&mut app, Event::New);
    let first = active(&app).unwrap();
    let _ = update(&mut app, Event::New);
    let second = active(&app).unwrap();
    let _ = update(&mut app, Event::Launch(first, Action::OpenKnowledge));
    assert_eq!(active(&app), Some(second));

    let _ = update(&mut app, Event::AppMenu(second, 0, iced::Point::ORIGIN));
    assert!(super::menu_open(&app));
    let _ = update(&mut app, Event::Launch(second, Action::ToggleWebLinksMenu));
    assert!(!super::menu_open(&app));
    assert!(crate::app::views::apps::bookmark_modal_open(&app));
    let _ = update(&mut app, Event::Launch(second, Action::ToggleWebLinksMenu));
    let _ = update(&mut app, Event::Launch(second, Action::OpenKnowledge));
    assert_eq!(app.navigation_tabs.screen, Screen::Project);
    assert_eq!(active(&app), Some(second));
    assert!(matches!(find(&app, second).unwrap().kind, Kind::App(super::apps::Page::Knowledge)));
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
    use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};

    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let mut app = project();
    app.navigation_tabs.project_path = Some(home.path().to_string_lossy().into_owned());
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
        let Kind::Terminal(Some(group)) = find(&app, id).unwrap().kind else {
            panic!("terminal launcher left an unbound tab")
        };
        assert_eq!(app.terminal.group_resource(group), Some(id));
        assert!(!app.terminal.group_panes(group).unwrap().is_empty());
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
        load_tab_id: Some(Box::new(editor_id.clone())),
        message: Box::new(PreviewMessage::OpenLoaded {
            path: path.into(),
            content: "hello".into(),
            truncated: false,
        }),
    });
    let _ = app.update(Message::Preview(Box::new(PreviewMessage::EditorEvent(
        iced_code_editor::Message::Paste("updated ".into()),
    ))));
    let editor = tab::active_document(&app).expect("edited resource");
    assert!(editor.is_dirty);
    let content = editor.editor.content();
    assert!(content.contains("updated "));
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("workspace-selection.txt"));

    let _ = app.update(Message::Preview(Box::new(PreviewMessage::OpenStandalone)));
    assert_eq!(app.navigation_tabs.screen, Screen::Preview);
    let editor = tab::active_document(&app).expect("standalone editor");
    assert_eq!(editor.scroll_id, editor_id);
    assert!(editor.is_dirty);
    assert_eq!(editor.editor.content(), content);
    let file = app.resource_tabs.tabs.iter()
        .find(|tab| matches!(&tab.kind, Kind::File(open) if open == path))
        .unwrap().id;
    let _ = super::remove(&mut app, file);
    let editor = tab::active_document(&app).expect("standalone editor still owns the file");
    assert_eq!(editor.scroll_id, editor_id);
    assert_eq!(editor.editor.content(), content);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn opening_a_panel_terminal_before_window_focus_binds_a_live_pane() {
    use crate::app::Message;
    use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};
    use crate::app::state::window_state::MainWindowState;
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::{Font, Pixels, Renderer, Size, mouse};
    use iced_runtime::UserInterface;

    let mut renderer = Renderer::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let mut app = project();
    let first = iced::window::Id::unique();
    let second = iced::window::Id::unique();
    app.register_primary_window(first);
    let mut other = MainWindowState::for_new_window(&app);
    other.navigation_tabs.screen = Screen::Project;
    other.navigation_tabs.project_path = Some(home.path().to_string_lossy().into_owned());
    app.insert_secondary_window(second, other);
    let send = |app: &mut App, event| {
        let _ = app.update(Message::ForWindow(second, Box::new(super::message(event))));
    };
    send(&mut app, Event::New);
    let id = app.with_window_context(second, |app| active(app).unwrap()).unwrap();
    send(&mut app, Event::OpenTerminal(id));
    assert_eq!(app.main_windows.active_id(), Some(first));
    assert!(app.terminal.resource_group().is_none());
    let widget = app.with_window_context(second, |app| {
        let group = app.terminal.resource_group().expect("terminal group before focus");
        assert_eq!(super::active_terminal(app), Some((id, Some(group))));
        assert_eq!(app.terminal.group_resource(group), Some(id));
        let active = app.terminal.active_id.expect("shell");
        assert!(app.terminal.panes.is_visible_tab(active));
        let mut ui = UserInterface::build(
            super::view(app, id),
            Size::new(800.0, 500.0),
            Default::default(),
            &mut renderer,
        );
        let mut messages = Vec::new();
        ui.update(
            &[iced::Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()))],
            mouse::Cursor::Unavailable,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        assert!(messages.iter().any(|message| matches!(
            message,
            Message::TerminalGroup(owner, inner)
                if *owner == group && crate::app::terminal::is_resize(inner)
        )));
        app.terminal.tabs.iter().find(|tab| tab.id == active).unwrap().term.widget_id().clone()
    }).unwrap();
    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(second))));
    assert_eq!(app.terminal.tabs.len(), 1);
    assert_eq!(app.terminal.tabs[0].term.widget_id(), &widget);

    // A shared tab can carry a group number from a different window.
    let _ = app.update(super::message(Event::New));
    super::bind_terminal_group(&mut app, id, u64::MAX);
    let _ = app.update(super::message(Event::Select(id)));
    assert_eq!(app.terminal.tabs.len(), 1);
    assert_eq!(app.terminal.tabs[0].term.widget_id(), &widget);
    assert_eq!(super::visible::terminal_groups(&app).next(), app.terminal.resource_group());
}

#[cfg(unix)]
#[test]
fn failed_terminal_launch_keeps_the_launcher_and_dock_for_retry() {
    use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};
    use crate::app::Shell;

    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let mut app = project();
    app.navigation_tabs.project_path = Some(home.path().to_string_lossy().into_owned());
    let dock = app.terminal.active_group();
    let shell = app.terminal.shell;
    app.terminal.shell = Shell::Cmd;
    let _ = app.update(super::message(Event::New));
    let id = active(&app).unwrap();
    let _ = app.update(super::message(Event::OpenTerminal(id)));
    assert_eq!(super::active_launcher(&app), Some(id));
    assert_eq!(app.terminal.active_group(), dock);
    assert_eq!(app.terminal.groups().count(), 1);
    assert!(app.toast_state.active_toast.is_some());
    app.terminal.shell = shell;
    let _ = app.update(super::message(Event::OpenTerminal(id)));
    assert_eq!(app.terminal.tabs.len(), 1);
    assert_eq!(app.terminal.group_resource(app.terminal.active_group()), Some(id));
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

    let toggle = Message::View(Box::new(ViewMessage::ToggleTerminalPanel));
    let _ = app.update(toggle.clone());
    assert!(cli_workbench::terminal_dock_visible(&app));
    assert_eq!(app.terminal.active_group(), dock_group);
    let dock_id = app.terminal.active_id;
    let resource_panes = app.terminal.group_panes(resource_group).unwrap();
    assert_ne!(dock_id, resource_panes.grid.get(resource_panes.focused).unwrap().active_id);

    let _ = app.update(Message::TerminalGroup(
        resource_group,
        Box::new(Message::Terminal(Box::new(TerminalMessage::GroupMenuOpen(resource_group, iced::Point::ORIGIN)))),
    ));
    assert_eq!(app.terminal.active_group(), resource_group);
    let _ = app.update(toggle);
    assert!(!cli_workbench::terminal_dock_visible(&app));
    assert_eq!(super::active_terminal(&app), Some((id, Some(resource_group))));

    let _ = app.update(Message::View(Box::new(ViewMessage::ToggleTerminalPanel)));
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
        let _ = app.update(Message::TerminalGroup(group, Box::new(Message::Terminal(Box::new(message)))));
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

#[test]
fn split_main_launchers_keep_drafts_and_replace_only_the_launching_pane() {
    use desktop_apps_ui::apps_tiles::Event as Action;
    use iced::widget::pane_grid::Direction;

    let mut app = App::new().0;
    let _ = update(&mut app, Event::NewMain);
    let first = active_promoted(&app).unwrap();
    let header = tabs::work_resource_tab_id(first);
    let _ = update(&mut app, Event::AddressChanged(first, "draft".into()));
    let _ = update(&mut app, Event::NewMain);
    let other = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::SplitMain(header.clone(), Direction::Left));
    let second = active_promoted(&app).unwrap();
    assert_ne!(second, other);
    assert!(!super::has_panel_tabs(&app));
    let _ = update(&mut app, Event::Launch(second, Action::OpenKnowledge));
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);
    assert!(find(&app, second).is_none());
    let group = app.navigation_tabs.active_group().unwrap();
    assert_eq!(group.header(), header);
    assert_eq!(group.focused(), "knowledge");
    assert_eq!(group.panes.grid.len(), 2);
    let _ = update(&mut app, Event::SplitMain("knowledge".into(), Direction::Down));
    let third = active_promoted(&app).unwrap();
    assert_eq!(app.navigation_tabs.active_group().unwrap().panes.grid.len(), 3);
    let _ = update(&mut app, Event::ClosePane(tabs::work_resource_tab_id(third)));
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);
    assert!(find(&app, third).is_none());
    assert!(matches!(&find(&app, first).unwrap().kind, Kind::New(query) if query == "draft"));
    let _ = tabs::update(&mut app, ViewMessage::TabClosed(header));
    assert!(app.navigation_tabs.tab_groups.is_empty());
    assert!(find(&app, first).is_none());
    assert_eq!(active_promoted(&app), Some(other));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn tab_shortcuts_respect_modals_and_exact_modifiers() {
    use crate::app::Message;
    use iced::keyboard::{Key, Modifiers};
    use iced::widget::pane_grid::Direction;

    let mut app = App::new().0;
    app.mobile_layout.select(LayoutPreference::Desktop);
    let key = |app: &App, letter: &str, modifiers| {
        super::shortcut(app, &Key::Character(letter.into()), modifiers)
    };
    let cmd = Modifiers::COMMAND;
    assert!(key(&app, "w", cmd).is_none());
    let _ = update(&mut app, Event::NewMain);
    let target = app.navigation_tabs.active_tab_id.clone().unwrap();
    assert!(matches!(
        key(&app, "d", cmd),
        Some(Message::View(view))
            if matches!(
                view.as_ref(),
                ViewMessage::ResourceTab(Event::SplitMain(id, Direction::Right)) if id == &target
            )
    ));
    assert!(key(&app, "d", Modifiers::empty()).is_none());
    assert!(key(&app, "w", cmd | Modifiers::SHIFT).is_none());
    assert!(key(&app, "d", cmd | Modifiers::ALT).is_none());
    app.navigation_panels.show_about_modal = true;
    assert!(key(&app, "w", cmd).is_none());
    app.navigation_panels.show_about_modal = false;
    let _ = update(
        &mut app,
        Event::PaneMenu(Some((target, super::PaneMenu::Blank(iced::Point::ORIGIN)))),
    );
    assert!(key(&app, "d", cmd | Modifiers::SHIFT).is_none());
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn visible_workbench_can_poll_without_accepting_input_from_another_pane() {
    use crate::app::cli_workbench::Surface;
    use iced::widget::pane_grid::Direction;

    let mut app = project();
    let _ = update(&mut app, Event::NewMain);
    let id = active_promoted(&app).unwrap();
    super::find_mut(&mut app, id).unwrap().kind = Kind::App(super::apps::Page::Workbench);
    let owner = tabs::work_resource_tab_id(id);
    let _ = update(&mut app, Event::SplitMain(owner.clone(), Direction::Right));
    assert!(Surface::Workbench.on_screen(&app));
    assert!(!Surface::Workbench.dialog_visible(&app));
    let _ = update(&mut app, Event::NewSubtab(owner));
    assert!(!Surface::Workbench.on_screen(&app));
}

#[test]
fn split_visibility_and_late_input_follow_the_owning_tab() {
    use crate::app::Message;
    use desktop_ui_controls::tab_panes::GridAction;
    use iced::widget::pane_grid::Direction;

    let mut app = App::new().0;
    let _ = update(&mut app, Event::NewMain);
    let first = active_promoted(&app).unwrap();
    let left = tabs::work_resource_tab_id(first);
    let _ = update(&mut app, Event::SplitMain(left.clone(), Direction::Right));
    let second = active_promoted(&app).unwrap();
    let right = tabs::work_resource_tab_id(second);
    let group = app.navigation_tabs.active_group().unwrap();
    let instance = group.panes.instance.clone();
    let stale = Message::ForPane(
        Box::new(instance.clone()), right.clone(),
        Box::new(super::message(Event::NewMain)),
    );
    let _ = update(&mut app, Event::NewSubtab(right));
    let third = active_promoted(&app).unwrap();
    let _ = app.update(stale);
    assert_eq!(active_promoted(&app), Some(third));
    assert!(super::visible::resource(&app, first));
    assert!(!super::visible::resource(&app, second));
    assert!(super::visible::resource(&app, third));
    let pane = app.navigation_tabs.active_group().unwrap().panes.focused;
    let _ = update(&mut app, Event::PaneGrid(instance, GridAction::TogglePaneMaximized(pane)));
    assert!(!super::visible::main(&app, &left));
    assert_eq!(super::visible::resources(&app).collect::<Vec<_>>(), [third]);
}

#[test]
fn closing_one_child_or_its_whole_pane_does_not_close_siblings() {
    use iced::widget::pane_grid::Direction;

    let mut app = App::new().0;
    let _ = update(&mut app, Event::NewMain);
    let first = active_promoted(&app).unwrap();
    let header = tabs::work_resource_tab_id(first);
    let _ = update(&mut app, Event::NewSubtab(header.clone()));
    let second = active_promoted(&app).unwrap();
    let group = app.navigation_tabs.active_group().unwrap();
    assert_eq!(group.panes.grid.len(), 1);
    assert_eq!(group.header(), header);
    let _ = update(&mut app, Event::CloseSubtab(tabs::work_resource_tab_id(second)));
    assert_eq!(active_promoted(&app), Some(first));
    assert!(app.navigation_tabs.tab_groups.is_empty());
    assert!(find(&app, second).is_none());

    let _ = update(&mut app, Event::SplitMain(header, Direction::Right));
    let right = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::NewSubtab(tabs::work_resource_tab_id(right)));
    let last = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::ClosePane(tabs::work_resource_tab_id(last)));
    assert_eq!(active_promoted(&app), Some(first));
    assert!(app.navigation_tabs.tab_groups.is_empty());
    assert!(find(&app, right).is_none());
    assert!(find(&app, last).is_none());
    assert_eq!(app.resource_tabs.tabs.len(), 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn panel_app_launch_does_not_use_the_main_strip() {
    use desktop_apps_ui::apps_tiles::Event as Action;
    use crate::app::git_workbench::Tab as GitTab;

    let mut app = project();
    let _ = app.navigation_tabs.begin_project("/workspace/one");
    let main = app.navigation_tabs.active_tab_id.clone();
    let count = app.navigation_tabs.open_tabs.len();
    for action in [
        Action::OpenGitWorkbench(GitTab::Combined),
        Action::OpenGitWorkbench(GitTab::Changes),
        Action::OpenGitWorkbench(GitTab::Files),
        Action::OpenCliWorkbench,
        Action::OpenWorkflowTool,
        Action::OpenThirdPartyAgents,
    ] {
        let _ = update(&mut app, Event::New);
        let id = active(&app).unwrap();
        let _ = update(&mut app, Event::Launch(id, action));
        assert_eq!(active(&app), Some(id));
        assert!(matches!(find(&app, id).unwrap().kind, Kind::App(_)));
        assert_eq!(app.navigation_tabs.active_tab_id, main);
        assert_eq!(app.navigation_tabs.open_tabs.len(), count);
        assert_eq!(app.navigation_tabs.screen, Screen::Project);
    }
    let _ = update(&mut app, Event::New);
    let id = active(&app).unwrap();
    let _ = update(&mut app, Event::Launch(id, Action::OpenFileEditor));
    assert_eq!(app.search.file_target, Some(desktop_search::FileTarget::NewTab(id)));
    assert_eq!(app.navigation_tabs.active_tab_id, main);
    assert_eq!(app.navigation_tabs.open_tabs.len(), count);
}

#[test]
fn panel_launchers_do_not_focus_existing_main_resources() {
    let mut app = project();
    let _ = app.navigation_tabs.begin_project("/workspace/one");
    let main = app.navigation_tabs.active_tab_id.clone();
    let path = "/workspace/one/shared.txt".to_owned();
    for kind in [Kind::Usage, Kind::File(path.clone())] {
        let id = insert(&mut app, kind);
        let _ = super::promote(&mut app, id);
        let _ = tabs::update(&mut app, ViewMessage::TabSelected(main.clone().unwrap()));
    }
    let count = app.navigation_tabs.open_tabs.len();
    let _ = update(&mut app, Event::New);
    let usage = active(&app).unwrap();
    let _ = update(&mut app, Event::OpenUsage(usage));
    assert_eq!(active(&app), Some(usage));
    let _ = update(&mut app, Event::New);
    let file = active(&app).unwrap();
    let _ = super::open_file(&mut app, path, Some(file));
    assert_eq!(active(&app), Some(file));
    assert_eq!(app.navigation_tabs.active_tab_id, main);
    assert_eq!(app.navigation_tabs.open_tabs.len(), count);
}

#[test]
fn duplicate_and_bulk_close_use_the_clicked_pane_and_keep_sibling_names() {
    use desktop_navigation::panel::tabs::TabCloseScope;
    use iced::widget::pane_grid::Direction;

    let mut app = App::new().0;
    let _ = update(&mut app, Event::NewMain);
    let first = active_promoted(&app).unwrap();
    let source = tabs::work_resource_tab_id(first);
    let _ = update(&mut app, Event::AddressChanged(first, "draft".into()));
    app.main_tabs.aliases.insert(source.clone(), "Original".into());
    let _ = update(&mut app, Event::SplitMain(source.clone(), Direction::Right));
    let right = app.navigation_tabs.active_tab_id.clone().unwrap();
    let _ = update(&mut app, Event::Duplicate(source.clone()));
    let copy = active_promoted(&app).unwrap();
    let copied = tabs::work_resource_tab_id(copy);
    assert_ne!(copy, first);
    let group = app.navigation_tabs.active_group().unwrap();
    let key = |id| group.key(id).unwrap();
    assert_eq!(group.panes.tabs_containing(key(&source)), &[key(&source), key(&copied)]);
    assert_eq!(app.main_tabs.aliases[&copied], "Original");
    let _ = update(&mut app, Event::AddressChanged(copy, "new".into()));
    assert!(matches!(&find(&app, first).unwrap().kind, Kind::New(query) if query == "draft"));
    app.main_tabs.aliases.insert(copied.clone(), "Copy".into());
    let _ = update(&mut app, Event::CloseSubtabs(copied.clone(), TabCloseScope::Left));
    assert!(find(&app, first).is_none());
    assert_eq!(app.main_tabs.aliases[&copied], "Copy");
    let _ = update(&mut app, Event::CloseSubtabs(copied, TabCloseScope::All));
    assert!(find(&app, copy).is_none());
    assert_eq!(app.navigation_tabs.active_tab_id.as_ref(), Some(&right));
}

#[test]
fn panel_title_actions_preserve_the_clicked_resource_and_do_not_promote_it() {
    use crate::app::main_tabs::Rename;

    let mut app = project();
    let original = insert(&mut app, Kind::Terminal(Some(42)));
    let key = tabs::work_resource_tab_id(original);
    let _ = update(&mut app, Event::New);
    let _ = update(&mut app, Event::ContextMenu(original, iced::Point::ORIGIN));
    let _ = update(&mut app, Event::Rename(key.clone()));
    assert!(app.resource_tabs.menu.is_none());
    let _ = app.rename_main_tab(Rename::Changed("日志".into()));
    let _ = app.rename_main_tab(Rename::Save);
    let _ = app.sync_tab_preferences();
    assert_eq!(app.main_tabs.aliases[&key], "日志");
    let _ = update(&mut app, Event::Duplicate(key));
    let copy = active(&app).unwrap();
    assert_ne!(copy, original);
    assert!(panel_owns(&app, copy));
    assert!(matches!(find(&app, copy).unwrap().kind, Kind::Terminal(None)));
    assert!(matches!(find(&app, original).unwrap().kind, Kind::Terminal(Some(42))));
    assert!(active_promoted(&app).is_none());
}

#[test]
fn duplicate_inactive_main_tab_places_the_copy_next_to_its_source() {
    let mut app = App::new().0;
    let _ = update(&mut app, Event::NewMain);
    let source = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::AddressChanged(source, "first".into()));
    let _ = update(&mut app, Event::NewMain);
    let other = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::Duplicate(tabs::work_resource_tab_id(source)));
    let copy = active_promoted(&app).unwrap();
    assert!(matches!(&find(&app, copy).unwrap().kind, Kind::New(query) if query == "first"));
    let ids: Vec<_> = app
        .navigation_tabs
        .open_tabs
        .iter()
        .filter_map(|tab| super::parse_work_resource_tab_id(&tab.id))
        .collect();
    assert_eq!(ids, [source, copy, other]);
    assert!(app.navigation_tabs.tab_groups.is_empty());
}
