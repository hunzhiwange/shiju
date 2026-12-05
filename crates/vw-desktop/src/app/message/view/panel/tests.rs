// 验证主面板消息向设置、标签、弹层和外部模块分派。

use super::{ViewMessage, update};
use crate::app::{App, Screen, message::view::MenuType};

fn test_app() -> App {
    App::new().0
}

#[test]
fn settings_message_routes_to_settings_update() {
    let mut app = test_app();
    app.navigation_panels.show_about_modal = false;

    let _task = update(&mut app, ViewMessage::ToggleAboutModal);

    assert!(app.navigation_panels.show_about_modal);
}

#[test]
fn popover_message_routes_to_popovers_update() {
    let mut app = test_app();
    app.popover_visibility.mode = false;

    let _task = update(&mut app, ViewMessage::ToggleModePopover);

    assert!(app.popover_visibility.mode);
}

#[test]
fn tab_message_routes_to_tabs_update() {
    let mut app = test_app();

    let _task = update(&mut app, ViewMessage::TabHovered(Some("usage".to_string())));

    assert_eq!(app.navigation_tabs.hovered_tab_id.as_deref(), Some("usage"));
}

#[test]
fn app_message_routes_to_apps_update() {
    let mut app = test_app();

    let _task = update(&mut app, ViewMessage::OpenApps);

    assert_eq!(app.navigation_tabs.screen, Screen::Apps);
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some("apps"));
    assert!(app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == "apps"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn file_editor_entry_opens_with_no_file_tabs() {
    use desktop_navigation::panel::tabs::EDITOR_TAB_ID;

    let mut app = test_app();
    let _ = crate::app::message::view::update(&mut app, ViewMessage::OpenApps);
    let _ = crate::app::message::view::update(&mut app, ViewMessage::OpenFileEditor);

    assert_eq!(app.navigation_tabs.screen, Screen::Preview);
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some(EDITOR_TAB_ID));
    assert!(app.navigation_tabs.preview_tabs.is_empty());
    assert!(app.navigation_tabs.active_preview_path.is_none());
    assert!(app.preview_state.blank_editor.text().is_empty());
}

#[test]
fn usage_message_routes_to_usage_update() {
    let mut app = test_app();
    app.session_state.active_session_id = None;

    let _task = update(&mut app, ViewMessage::UsageStepToggled(7));

    assert!(app.usage_panel.usage_step_expanded.contains(&7));
    assert!(app.usage_panel.usage_step_raw_loading.is_empty());
}

#[test]
fn web_message_routes_to_web_update() {
    let mut app = test_app();

    let _task =
        update(&mut app, ViewMessage::WebBookmarkTitleChanged("Rust reference".to_string()));

    assert_eq!(app.web_navigation.web_bookmark_title_input, "Rust reference");
}

#[test]
fn external_message_routes_to_external_update_without_project() {
    let mut app = test_app();
    app.navigation_panels.active_menu = Some(MenuType::OpenExternal);
    app.navigation_tabs.project_path = None;

    let _task = update(&mut app, ViewMessage::OpenProjectInExternalPreferred);

    assert_eq!(app.navigation_panels.active_menu, None);
    assert!(app.navigation_tabs.project_path.is_none());
}

#[test]
fn replay_snapshot_message_is_ignored_by_panel_router() {
    let mut app = test_app();
    app.navigation_panels.show_about_modal = true;

    let _task =
        update(&mut app, ViewMessage::ReplaySessionFromSnapshot("snapshot.json".to_string()));

    assert!(app.navigation_panels.show_about_modal);
}

#[test]
fn close_request_routes_without_mutating_window_registration() {
    let mut app = test_app();
    app.lifecycle.close_to_tray = false;
    let main_window_id = iced::window::Id::unique();
    let task_pet_window_id = iced::window::Id::unique();
    app.main_window_id = Some(main_window_id);
    app.task_pet_window_id = Some(task_pet_window_id);

    let task = update(&mut app, ViewMessage::CloseRequested(main_window_id));
    let _ = std::hint::black_box(task);

    assert_eq!(app.main_window_id, Some(main_window_id));
    assert_eq!(app.task_pet_window_id, Some(task_pet_window_id));
    assert!(app.shutdown_requested);
}

#[test]
fn unrelated_message_is_ignored_by_panel_router() {
    let mut app = test_app();
    app.navigation_panels.show_about_modal = true;

    let _task = update(&mut app, ViewMessage::ActivityAnimationTick);

    assert!(app.navigation_panels.show_about_modal);
}
