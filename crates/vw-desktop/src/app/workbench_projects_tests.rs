use super::*;
use crate::app::cli_workbench::workspace::storage_dir;
use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};
use crate::app::message::ViewMessage;
use crate::app::state::NativeStartupState;

#[test]
fn task_settings_project_sidebar_searches_and_switches_without_moving_the_workspace() {
    use crate::app::project_order::ordered_projects;
    use desktop_settings_shell::SystemTab;

    let (_lock, home, _guard) = temp_home();
    let alpha = home.path().join("alpha").to_str().unwrap().to_owned();
    let beta = home.path().join("beta").to_str().unwrap().to_owned();
    let (mut app, _) = App::new();
    app.navigation_tabs.project_path = Some(alpha.clone());
    app.navigation_panels.show_system_settings = true;
    app.navigation_panels.system_settings_tab = SystemTab::TaskLabels;
    apply_catalog(&mut app, vec![
        CliWorkbenchProject {
            id: "first".into(), name: "Alpha".into(), directory: alpha.clone(), sessions: Vec::new(),
        },
        CliWorkbenchProject {
            id: "second".into(), name: "Beta".into(), directory: beta.clone(), sessions: Vec::new(),
        },
    ]);

    let list = ProjectList::TaskSettings;
    assert_eq!(ordered_projects(&app, list, false).len(), 2);
    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::SearchOpened(list))));
    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::SearchChanged(list, "BETA".into()))));
    assert_eq!(ordered_projects(&app, list, true), vec![(beta.as_str(), "Beta")]);
    let _ = app.update(Message::TaskSettingsProjectSelected(beta.clone()));
    assert_eq!(task_settings::project_path(&app), Some(beta.as_str()));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(alpha.as_str()));

    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::OpenMenu(
        list, None, beta.clone(), Point::ORIGIN,
    ))));
    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::Remove)));
    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::RemoveConfirmed(beta))));
    assert!(app.navigation_panels.show_system_settings);
    assert_eq!(task_settings::project_path(&app), Some(alpha.as_str()));
    assert_eq!(ordered_projects(&app, list, false), vec![(alpha.as_str(), "Alpha")]);

    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::ToggleTaskSettingsSidebar)));
    assert!(app.workbench_projects.search(list).is_none());
}

#[test]
fn project_selection_follows_the_latest_choice_from_each_surface() {
    use crate::app::cli_workbench::{Action, Event as CliEvent};
    use crate::app::git_workbench::{Event as GitEvent, Tab};
    use crate::app::message::TerminalMessage;
    use vw_api_types::cli_workbench::CliWorkbenchProjects;

    let (_lock, home, _guard) = temp_home();
    set_gateway_port(1);
    let first = tempfile::tempdir_in(home.path()).unwrap();
    let second = tempfile::tempdir_in(home.path()).unwrap();
    let first = first.path().to_str().unwrap();
    let second = second.path().to_str().unwrap();
    let catalog = [("first", first), ("second", second)].map(|(id, directory)| CliWorkbenchProject {
        id: id.to_owned(),
        name: id.to_owned(),
        directory: directory.to_owned(),
        sessions: Vec::new(),
    });

    let (mut app, _) = App::new();
    let window = iced::window::Id::unique();
    app.register_window_ids(window, None);
    let _ = app.open_project(first.to_owned());
    let chat_tab = app.navigation_tabs.active_tab_id.clone().unwrap();
    apply_catalog(&mut app, catalog.to_vec());
    app.terminal.set_visible(false);
    let _ = app.update(Message::GitWorkbench(Box::new(GitEvent::Open(Tab::Combined))));
    let _ = app.update(Message::CliWorkbench(Box::new(CliEvent::Open { backend: None, native_app: None })));
    let cli_snapshot = CliWorkbenchProjects {
        preferred_project: None,
        terminal_available: false,
        projects: catalog.to_vec(),
    };
    let _ = app.update(Message::CliWorkbench(Box::new(CliEvent::Response(
        window, 1, Action::ProjectsLoaded(1, 1, Ok((cli_snapshot, false))),
    ))));

    let _ = app.update(Message::CliWorkbench(Box::new(CliEvent::Window(
        window, Action::SelectProject("second".into()),
    ))));
    assert_eq!(app.navigation_tabs.screen, Screen::CliWorkbench);
    assert_eq!(app.terminal_project_path(), Some(second));
    assert!(!app.terminal.is_visible);

    let _ = app.update(Message::GitWorkbench(Box::new(GitEvent::ProjectsReady(
        1, Ok(catalog.into_iter().map(Into::into).collect()),
    ))));
    assert_eq!(app.git_workbench.project_directory(), Some(second));

    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(Tab::Combined.id().into()))));
    let _ = app.update(Message::GitWorkbench(Box::new(GitEvent::SelectProject("first".into()))));
    assert_eq!(app.navigation_tabs.screen, Screen::GitWorkbench);
    assert_eq!(app.cli_workbench.switcher_project_directory(), Some(first));
    assert_eq!(app.terminal_project_path(), Some(first));

    app.terminal.set_visible(true);
    let _ = app.update(Message::Terminal(Box::new(TerminalMessage::SelectProject(second.to_owned()))));
    assert_eq!(app.navigation_tabs.screen, Screen::GitWorkbench);
    assert_eq!(app.git_workbench.project_directory(), Some(second));
    assert_eq!(app.cli_workbench.switcher_project_directory(), Some(second));
    assert_eq!(app.terminal_project_path(), Some(second));
    assert!(app.terminal.is_visible);

    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(chat_tab))));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(first));
    assert_eq!(app.terminal_project_path(), Some(second));

    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.terminal.set_visible(true);
    for path in [first, second] {
        let _ = app.update(Message::Terminal(Box::new(TerminalMessage::SelectProject(path.to_owned()))));
        assert_eq!(app.navigation_tabs.screen, Screen::Project);
        assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(path));
        assert_eq!(app.terminal_project_path(), Some(path));
        assert!(app.terminal.is_visible);
    }

    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::WorkspacePickerChanged(true))));
    assert!(workspace_picker_open(&app));
    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::WorkspaceProjectSelected(first.to_owned()))));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(first));
    assert_eq!(app.terminal_project_path(), Some(first));
    assert!(app.terminal.is_visible);
}

fn startup_preferences(app: &mut App, preferences: serde_json::Value) {
    let _ = app.startup_configuration.load(crate::app::config::gateway_client_endpoint());
    let snapshot = crate::app::impls::StartupGatewaySnapshot {
        preferences: Some(Ok(preferences)),
        system: None,
        agent: None,
        catalog: None,
        tools: None,
        external_apps: None,
    };
    let _ = app.update(Message::StartupGatewaySnapshotLoaded(1, Box::new(snapshot)));
}

#[test]
fn startup_restores_last_project_without_terminal_tabs() {
    let (_lock, home, _guard) = temp_home();
    set_gateway_port(41047);
    let fallback = tempfile::tempdir_in(home.path()).unwrap();
    let last = tempfile::tempdir_in(home.path()).unwrap();
    let fallback_path = fallback.path().to_str().unwrap();
    let last_path = last.path().to_str().unwrap();
    let endpoint = crate::app::config::gateway_client_endpoint();
    let storage = storage_dir(&endpoint).unwrap();

    let (mut app, _) = App::new();
    let _ = app.open_project(fallback_path.to_owned());
    let _ = app.open_project(last_path.to_owned());
    let _ = app.update(Message::View(Box::new(ViewMessage::GoHome)));
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    write_json(&storage.join("active-terminal.json"), &"workbench").unwrap();

    let catalog = [fallback_path, last_path].map(|path| CliWorkbenchProject {
        id: path.to_owned(),
        name: path.to_owned(),
        directory: path.to_owned(),
        sessions: Vec::new(),
    });
    let restart = || {
        let (mut app, _) = App::new();
        app.startup_state = NativeStartupState::Ready;
        startup_preferences(&mut app, serde_json::json!({}));
        let _ = refresh_catalog(&mut app, false);
        let request = app.workbench_projects.catalog_request;
        let _ = update(
            &mut app,
            Event::CatalogLoaded(request, scope_key(&endpoint), false, Ok(catalog.to_vec())),
        );
        assert_eq!(app.navigation_tabs.screen, Screen::Project);
        let _ = app.update(Message::BootstrapAppConfig(Ok(Box::new(serde_json::json!({
            "show_terminal": true
        })))));
        assert!(!app.terminal.is_visible);
        assert!(app.terminal.tabs.is_empty());
        app.navigation_tabs.project_path.unwrap()
    };

    assert_eq!(restart(), last_path);
    write_json(
        &storage.join("active-terminal.json"),
        &serde_json::json!({ "project_terminal": fallback_path }),
    )
    .unwrap();
    assert_eq!(restart(), last_path);
    last.close().unwrap();
    assert_eq!(restart(), fallback_path);
}

#[test]
fn catalog_before_preferences_respects_saved_order_and_closed_projects() {
    use gateway_desktop_settings::OPEN_PROJECT_TABS_PREF_KEY as TABS;
    use serde_json::json;

    let (_lock, home, _guard) = temp_home();
    set_gateway_port(41047);
    let first = tempfile::tempdir_in(home.path()).unwrap();
    let last = tempfile::tempdir_in(home.path()).unwrap();
    let a = first.path().to_str().unwrap();
    let b = last.path().to_str().unwrap();
    let endpoint = crate::app::config::gateway_client_endpoint();
    let restart = |paths: serde_json::Value| {
        crate::app::message::terminal::workspace::remember_project(b);
        let (mut app, _) = App::new();
        app.startup_state = NativeStartupState::Ready;
        let _ = refresh_catalog(&mut app, false);
        let request = app.workbench_projects.catalog_request;
        let projects = [b, a].map(|path| CliWorkbenchProject {
            id: path.into(), name: path.into(), directory: path.into(), sessions: Vec::new(),
        });
        let _ = update(
            &mut app,
            Event::CatalogLoaded(request, scope_key(&endpoint), false, Ok(projects.to_vec())),
        );
        assert_eq!(app.navigation_tabs.screen, Screen::Home);
        startup_preferences(&mut app, json!({(TABS): paths}));
        app
    };
    let app = restart(json!([a, b]));
    assert_eq!(app.navigation_tabs.open_project_paths().collect::<Vec<_>>(), [a, b]);
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(b));
    assert!(!app.workspace_state.project_sessions_loading.contains(a));
    assert!(app.workspace_state.project_sessions_loading.contains(b));

    let app = restart(json!([b, {"id": "apps"}, {"id": "git_workbench"}]));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(b));
    assert_eq!(
        app.navigation_tabs.open_tabs.iter().map(|tab| tab.screen).collect::<Vec<_>>(),
        [Screen::Home, Screen::Project, Screen::GitWorkbench]
    );
    assert!(!app.desktop_preference_edited(&crate::app::config::preferences_scope(&endpoint), TABS));

    let app = restart(json!([a]));
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    assert_eq!(app.navigation_tabs.open_project_paths().collect::<Vec<_>>(), [a]);
    let app = restart(json!([]));
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    assert_eq!(app.navigation_tabs.open_project_paths().count(), 0);
}

#[test]
fn workspace_picker_tracks_owning_window_and_switches_project_cleanly() {
    use crate::app::state::window_state::MainWindowState;

    let (_lock, home, _guard) = temp_home();
    set_gateway_port(1);
    let alpha_dir = tempfile::tempdir_in(home.path()).unwrap();
    let beta_dir = tempfile::tempdir_in(home.path()).unwrap();
    let alpha = alpha_dir.path().to_str().unwrap().to_owned();
    let beta = beta_dir.path().to_str().unwrap().to_owned();

    let (mut app, _) = App::new();
    let win_a = iced::window::Id::unique();
    let win_b = iced::window::Id::unique();
    app.register_window_ids(win_a, None);
    let _ = app.open_project(alpha.clone());
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    apply_catalog(
        &mut app,
        vec![
            CliWorkbenchProject {
                id: "alpha".into(),
                name: "Alpha".into(),
                directory: alpha.clone(),
                sessions: Vec::new(),
            },
            CliWorkbenchProject {
                id: "beta".into(),
                name: "Beta".into(),
                directory: beta.clone(),
                sessions: Vec::new(),
            },
        ],
    );

    let mut state_b = MainWindowState::new_default();
    state_b.navigation_tabs.screen = Screen::Project;
    state_b.navigation_tabs.project_path = Some(alpha.clone());
    state_b.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.insert_secondary_window(win_b, state_b);

    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::WorkspacePickerChanged(true))));
    assert!(workspace_picker_open(&app));

    let _ = app.update(Message::ForWindow(
        win_b,
        Box::new(Message::View(Box::new(ViewMessage::PointerMoved(10.0, 20.0)))),
    ));
    assert!(workspace_picker_open(&app));

    app.main_windows.enter_background_update();
    assert!(app.swap_in_window(win_b));
    assert_eq!(active_workspace_picker(&app), None);
    assert!(!workspace_picker_open(&app));
    assert!(app.swap_in_window(win_a));
    app.main_windows.leave_background_update();
    assert!(workspace_picker_open(&app));

    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::WorkspaceProjectSelected(beta.clone()))));
    assert!(!workspace_picker_open(&app));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(beta.as_str()));
}
