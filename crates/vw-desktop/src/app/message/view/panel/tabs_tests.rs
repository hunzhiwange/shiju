use super::update;
use crate::app::message::PreviewMessage;
use crate::app::message::ViewMessage;
use crate::app::state::AppTab;
use crate::app::{App, Message, Screen};
use desktop_navigation::panel::tabs::EDITOR_TAB_ID;

fn test_app() -> App {
    App::new().0
}

fn tab(id: &str, screen: Screen, project_path: Option<&str>) -> AppTab {
    AppTab {
        id: id.to_string(),
        title: id.to_string(),
        screen,
        project_path: project_path.map(str::to_owned),
    }
}

#[test]
fn restored_projects_are_lazy_and_closed_tabs_ignore_late_preferences() {
    use desktop_navigation::panel::tabs::TabCloseScope;
    use gateway_desktop_settings::OPEN_PROJECT_TABS_PREF_KEY as TABS;
    use serde_json::json;

    let mut app = test_app();
    let preferences = json!({(TABS): ["/repo/b", null, "", " ", "/repo/a", "/repo/b"]});
    app.apply_bootstrap_app_config(preferences.clone());
    app.apply_bootstrap_app_config(preferences.clone());
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    assert!(app.navigation_tabs.project_path.is_none());
    assert!(app.workspace_state.project_sessions_loading.is_empty());
    assert_eq!(
        app.navigation_tabs.open_project_paths().collect::<Vec<_>>(),
        ["/repo/b", "/repo/a"]
    );
    assert_eq!(app.navigation_tabs.deferred_project_tabs.len(), 2);

    let _ = update(&mut app, ViewMessage::TabSelected("project_/repo/a".into()));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/repo/a"));
    assert!(app.workspace_state.project_sessions_loading.contains("/repo/a"));
    assert!(!app.workspace_state.project_sessions_loading.contains("/repo/b"));
    assert_eq!(app.navigation_tabs.deferred_project_tabs.len(), 1);

    let _ = update(&mut app, ViewMessage::TabClosed("project_/repo/a".into()));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/repo/b"));
    assert!(app.workspace_state.project_sessions_loading.contains("/repo/b"));
    assert!(app.navigation_tabs.deferred_project_tabs.is_empty());
    app.apply_bootstrap_app_config(preferences.clone());
    assert_eq!(app.navigation_tabs.open_project_paths().collect::<Vec<_>>(), ["/repo/b"]);

    let _ = update(&mut app, ViewMessage::CloseTabs("project_/repo/b".into(), TabCloseScope::All));
    app.apply_bootstrap_app_config(preferences);
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    assert_eq!(app.navigation_tabs.open_project_paths().count(), 0);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn downloads_reuses_the_tab_and_preserves_the_browser_tab() {
    use crate::app::webview_runtime::{download_tab::TAB_ID, open_downloads};

    let mut app = test_app();
    app.navigation_tabs.open_tabs.push(tab("browser-project", Screen::Project, Some("/project-a")));
    let _ = update(&mut app, ViewMessage::TabSelected("browser-project".into()));

    let _ = open_downloads(&mut app);
    let _ = open_downloads(&mut app);

    assert_eq!(app.navigation_tabs.screen, Screen::WebviewDownloads);
    assert_eq!(app.navigation_tabs.open_tabs.iter().filter(|tab| tab.id == TAB_ID).count(), 1);
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/project-a"));

    let _ = update(&mut app, ViewMessage::TabClosed(TAB_ID.into()));
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some("browser-project"));
}

#[test]
fn go_home_archives_project_preview_and_clears_project_context() {
    let mut app = test_app();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/project-a".to_string());
    app.workspace_state.project_id = Some("project-a".to_string());
    app.navigation_tabs.active_preview_path = Some("/project-a/src/main.rs".to_string());
    app.navigation_tabs.preview_tab_menu_path = Some("/project-a/src/main.rs".to_string());
    app.navigation_tabs.preview_tab_menu_pos = Some(iced::Point::new(12.0, 24.0));

    let _ = update(&mut app, ViewMessage::GoHome);

    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some("home"));
    assert_eq!(app.navigation_tabs.project_path, None);
    assert_eq!(app.workspace_state.project_id, None);
    assert_eq!(app.navigation_tabs.active_preview_path, None);
    assert_eq!(
        app.navigation_tabs.project_preview_active_path.get("/project-a"),
        Some(&Some("/project-a/src/main.rs".to_string()))
    );
    assert!(app.navigation_tabs.project_preview_tabs.contains_key("/project-a"));
    assert_eq!(app.navigation_tabs.preview_tab_menu_path, None);
    assert_eq!(app.navigation_tabs.preview_tab_menu_pos, None);
}

#[test]
fn tab_selected_knowledge_initializes_knowledge_without_project_switch() {
    let mut app = test_app();
    app.navigation_tabs.open_tabs.push(tab("knowledge", Screen::Knowledge, None));

    let _load_task = update(&mut app, ViewMessage::TabSelected("knowledge".to_string()));

    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some("knowledge"));
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);
    assert_eq!(app.navigation_tabs.project_path, None);
    assert!(app.knowledge.loading_status);
}

#[test]
fn leaving_task_board_via_home_closes_task_configuration() {
    use crate::app::message::task_board::TAB_ID;

    let mut app = test_app();
    app.navigation_tabs.open_tabs.push(tab(TAB_ID, Screen::TaskBoard, None));
    app.navigation_tabs.active_tab_id = Some(TAB_ID.into());
    app.navigation_tabs.screen = Screen::TaskBoard;
    app.navigation_panels.show_system_settings = true;
    app.navigation_panels.system_settings_tab = desktop_settings_shell::SystemTab::TaskLabels;
    app.task_settings_project = Some("/project-a".into());

    let _ = update(&mut app, ViewMessage::TabSelected("home".into()));

    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    assert!(!app.navigation_panels.show_system_settings);
    assert!(app.task_settings_project.is_none());
}

#[test]
fn selecting_task_board_from_another_project_starts_loading_tasks() {
    use crate::app::message::task_board::TAB_ID;

    for cached in [false, true] {
        let mut app = test_app();
        app.navigation_tabs.screen = Screen::Project;
        app.navigation_tabs.project_path = Some("/project-a".into());
        app.navigation_tabs.open_tabs.push(tab(TAB_ID, Screen::TaskBoard, Some("/project-b")));
        if cached {
            app.workspace_state
                .file_index_cache
                .insert("/project-b".into(), vec!["README.md".into()]);
        }

        let _ = update(&mut app, ViewMessage::TabSelected(TAB_ID.into()));

        assert_eq!(app.navigation_tabs.screen, Screen::TaskBoard);
        assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/project-b"));
        assert!(app.task_board.task_board_loading, "file index cached: {cached}");
    }
}

#[test]
fn dropped_file_tabs_restore_their_editors_after_switching_home_and_project() {
    let mut app = test_app();
    let first = "/tmp/first.md";
    let second = "/tmp/second.md";
    app.navigation_tabs.open_tabs.push(tab("project-a", Screen::Project, Some("/project-a")));
    let _ = app.update(Message::View(Box::new(ViewMessage::DroppedFilePath(first.into()))));
    let _ = app.update(Message::PreviewIoFinished {
        project_path: None,
        load_tab_id: None,
        message: Box::new(PreviewMessage::OpenLoaded {
            path: first.into(),
            content: "first file".into(),
            truncated: false,
        }),
    });
    let _ = app.update(Message::View(Box::new(ViewMessage::DroppedFilePath(second.into()))));
    let _ = update(&mut app, ViewMessage::TabSelected("project-a".into()));
    assert!(app.navigation_tabs.preview_tabs.is_empty());

    let _ = app.update(Message::PreviewIoFinished {
        project_path: None,
        load_tab_id: None,
        message: Box::new(PreviewMessage::OpenLoaded {
            path: second.into(),
            content: "second file".into(),
            truncated: false,
        }),
    });
    assert!(app.navigation_tabs.preview_tabs.is_empty());
    let _ = update(&mut app, ViewMessage::TabSelected("home".into()));
    let _ = update(&mut app, ViewMessage::TabSelected(EDITOR_TAB_ID.into()));
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some(second));

    for (path, content) in [(second, "second file"), (first, "first file"), (second, "second file")]
    {
        assert_eq!(app.navigation_tabs.screen, Screen::Preview);
        assert_eq!(app.navigation_tabs.project_path, None);
        let _ = app.update(Message::Preview(Box::new(PreviewMessage::Select(path.into()))));
        assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some(path));
        let editor =
            &app.navigation_tabs.preview_tabs.iter().find(|tab| tab.path == path).unwrap().editor;
        assert_eq!(editor.content(), content);
        let _ = update(&mut app, ViewMessage::TabSelected("home".into()));
        let _ = update(&mut app, ViewMessage::TabSelected(EDITOR_TAB_ID.into()));
        assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some(path));
    }
}
