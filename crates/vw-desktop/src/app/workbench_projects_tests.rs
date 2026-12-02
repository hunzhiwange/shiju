use super::*;
use crate::app::cli_workbench::workspace::storage_dir;
use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};
use crate::app::message::ViewMessage;
use crate::app::state::NativeStartupState;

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
    let _ = app.update(Message::View(ViewMessage::GoHome));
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
        let _ = refresh_catalog(&mut app, false);
        let request = app.workbench_projects.catalog_request;
        let _ = update(
            &mut app,
            Event::CatalogLoaded(request, scope_key(&endpoint), false, Ok(catalog.to_vec())),
        );
        assert_eq!(app.navigation_tabs.screen, Screen::Project);
        let _ = app.update(Message::BootstrapAppConfig(Ok(serde_json::json!({
            "show_terminal": true
        }))));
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
