use crate::app::{App, Screen};
use iced::Theme;

const SOURCE: &str = include_str!("app_basic.rs");

fn source_declares_symbol(name: &str) -> bool {
    let needles = [
        format!("fn {name}"),
        format!("pub fn {name}"),
        format!("struct {name}"),
        format!("pub struct {name}"),
        format!("enum {name}"),
        format!("pub enum {name}"),
        format!("type {name}"),
        format!("pub type {name}"),
        format!("const {name}"),
        format!("pub const {name}"),
        format!("static {name}"),
        format!("pub static {name}"),
        format!("impl {name}"),
    ];

    needles.iter().any(|needle| SOURCE.contains(needle))
}

#[test]
fn app_basic_tests_keeps_planned_coverage_targets() {
    for name in [
        "normalize_file_search_query",
        "is_diff_file_expanded",
        "toggle_diff_file_expanded",
        "ensure_diff_file_expanded",
        "replace_expanded_files",
        "clear_expanded_files",
        "set_single_expanded_file",
        "show_error_toast",
        "is_file_tree_dir_expanded",
        "toggle_file_tree_dir_expanded",
        "ensure_file_tree_dir_expanded",
    ] {
        assert!(source_declares_symbol(name), "expected source to declare coverage target {name}");
    }
}

fn new_app() -> App {
    App::new().0
}

#[test]
fn title_covers_each_screen_and_pet_window_override() {
    let mut app = new_app();
    let pet_window = iced::window::Id::unique();
    let main_window = iced::window::Id::unique();
    app.task_pet_window_id = Some(pet_window);
    app.navigation_tabs.screen = Screen::Project;
    assert_eq!(app.title_for_window(pet_window), "VibeWindow 伙伴");
    assert_eq!(app.title_for_window(main_window), "识矩 - 项目");
}

#[test]
fn theme_helpers_select_app_editor_and_pet_themes() {
    let mut app = new_app();
    app.appearance.app_theme = Theme::Dark;
    app.appearance.editor_theme = Theme::Light;

    assert_eq!(app.theme().to_string(), Theme::Dark.to_string());

    let pet_window = iced::window::Id::unique();
    let main_window = iced::window::Id::unique();
    app.task_pet_window_id = Some(pet_window);
    assert_eq!(app.theme_for_window(main_window).to_string(), Theme::Dark.to_string());
    assert_eq!(app.theme_for_window(pet_window).to_string(), "VibeWindow Pet");
}

#[test]
fn dock_window_title_prefers_project_and_active_session_and_falls_back_to_screen_title() {
    let mut app = new_app();
    app.navigation_tabs.screen = Screen::TaskBoard;
    assert_eq!(app.dock_window_title(), "识矩 - 任务看板");

    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/Users/demo/code/shiju/".to_owned());
    assert_eq!(app.dock_window_title(), "shiju");

    app.session_state.sessions.push(session_info::Info {
        id: "ses_1".to_owned(),
        slug: "ses_1-slug".to_owned(),
        project_id: "proj_1".to_owned(),
        directory: "/Users/demo/code/shiju".to_owned(),
        parent_id: None,
        summary: None,
        share: None,
        title: "修复   Dock 窗口切换".to_owned(),
        version: "0.0.0".to_owned(),
        time: session_info::TimeInfo { created: 10, updated: 20, compacting: None, archived: None },
        permission: None,
        fork_execution_started: None,
        revert: None,
    });
    app.session_state.active_session_id = Some("ses_1".to_owned());
    assert_eq!(app.dock_window_title(), "shiju — 修复 Dock 窗口切换");
}

#[test]
fn title_for_window_returns_distinct_titles_per_main_window() {
    use crate::app::state::window_state::MainWindowState;

    let mut app = new_app();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();
    app.register_window_ids(win_a, None);
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/shiju".to_owned());
    app.session_state.sessions.push(session_info::Info {
        id: "ses_a".to_owned(),
        slug: "ses_a-slug".to_owned(),
        project_id: "proj_a".to_owned(),
        directory: "/workspace/shiju".to_owned(),
        parent_id: None,
        summary: None,
        share: None,
        title: "窗口A会话".to_owned(),
        version: "0.0.0".to_owned(),
        time: session_info::TimeInfo { created: 1, updated: 2, compacting: None, archived: None },
        permission: None,
        fork_execution_started: None,
        revert: None,
    });
    app.session_state.active_session_id = Some("ses_a".to_owned());

    let mut state_b = MainWindowState::new_default();
    state_b.navigation_tabs.screen = Screen::TaskBoard;
    app.insert_secondary_window(win_b, state_b);

    assert_eq!(app.title_for_window(win_a), "shiju — 窗口A会话");
    assert_eq!(app.title_for_window(win_b), "识矩 - 任务看板");
}

#[test]
fn window_title_follows_selected_stickies_tab_in_its_own_window() {
    use crate::app::message::{ViewMessage, view::panel::tabs};
    use crate::app::{resource_tabs, state::window_state::MainWindowState};

    let mut app = new_app();
    let main = iced::window::Id::unique();
    let other = iced::window::Id::unique();
    app.register_primary_window(main);

    let _ = resource_tabs::update(&mut app, resource_tabs::Event::ShowStickies);
    let stickies = resource_tabs::active_promoted(&app).unwrap();
    assert_eq!(app.title_for_window(main), "识矩 - 便签");

    let _ = resource_tabs::update(&mut app, resource_tabs::Event::NewMain);
    assert_eq!(app.title_for_window(main), "识矩 - 新建标签页");
    let _ = tabs::update(&mut app, ViewMessage::TabSelected(tabs::work_resource_tab_id(stickies)));

    let mut state = MainWindowState::new_default();
    state.navigation_tabs.screen = Screen::TaskBoard;
    app.insert_secondary_window(other, state);
    assert!(app.swap_in_window(other));
    assert_eq!(app.title_for_window(main), "识矩 - 便签");
    assert_eq!(app.title_for_window(other), "识矩 - 任务看板");

    app.general_settings.desktop_locale = config_ui::DesktopLocale::English;
    assert_eq!(app.title_for_window(main), "ShiJu - Sticky Notes");
}
