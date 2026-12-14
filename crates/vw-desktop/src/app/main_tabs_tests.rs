use super::*;
use crate::app::message::ViewMessage;
use desktop_navigation::panel::tabs::TabCloseScope;

fn layout(app: &App) -> Value {
    json!(snapshot(app))
}

#[test]
fn mixed_layout_restores_once_and_closing_a_tab_activates_its_neighbor() {
    let mut app = App::new().0;
    let preferences = json!({(KEY): [
        "/repo/a", {"id": "projects", "title": "untrusted"}, {"id": "projects"},
        {"id": "home"}, {"id": "unknown"}, {"id": "task_board"},
        {"id": "task_board", "project_path": "/repo/b"}, {"id": "knowledge"}
    ]});
    app.apply_bootstrap_app_config(preferences.clone());
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    assert_eq!(app.navigation_tabs.open_tabs.len(), 5);
    assert_ne!(app.navigation_tabs.open_tabs[2].title, "untrusted");
    assert_eq!(
        layout(&app),
        json!([
            "/repo/a", {"id": "projects"}, {"id": "task_board", "project_path": "/repo/b"},
            {"id": "knowledge"}
        ])
    );
    assert!(!app.knowledge.loading_status);
    let _ = app.update(Message::View(ViewMessage::TabSelected("projects".into())));
    assert_eq!(app.navigation_tabs.screen, Screen::Projects);
    assert!(!app.knowledge.loading_status);
    let _ = app.update(Message::View(ViewMessage::TabClosed("projects".into())));
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);
    assert!(app.knowledge.loading_status);
    assert_eq!(
        layout(&app),
        json!([
            "/repo/a", {"id": "task_board", "project_path": "/repo/b"}, {"id": "knowledge"}
        ])
    );
    let _ =
        app.update(Message::View(ViewMessage::CloseTabs("knowledge".into(), TabCloseScope::All)));
    app.apply_bootstrap_app_config(preferences);
    assert_eq!(layout(&app), json!([]));
    assert_eq!(app.navigation_tabs.open_tabs.len(), 1);
    assert!(app.main_tabs.deferred.is_empty());
}

#[test]
fn aliases_follow_reordered_tabs_without_changing_their_targets() {
    let mut app = App::new().0;
    app.apply_bootstrap_app_config(json!({(KEY): ["/repo/a", {"id": "projects"}]}));
    let rename = |app: &mut App, event| {
        let _ = app.update(Message::View(ViewMessage::RenameTab(event)));
    };
    rename(&mut app, Rename::Start("home".into()));
    assert!(app.main_tabs.rename.is_none());
    for (id, name) in [("projects", "  常用项目  "), ("project_/repo/a", "工作目录")] {
        rename(&mut app, Rename::Start(id.into()));
        rename(&mut app, Rename::Changed(name.into()));
        rename(&mut app, Rename::Save);
    }
    let _ =
        app.update(Message::View(ViewMessage::MoveTab("projects".into(), "project_/repo/a".into())));
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    assert!(app.main_tabs.deferred.contains("projects"));
    let saved = layout(&app);
    assert_eq!(
        saved,
        json!([
            {"tab": {"id": "projects"}, "alias": "常用项目"},
            {"tab": "/repo/a", "alias": "工作目录"}
        ])
    );

    let mut restored = App::new().0;
    restored.apply_bootstrap_app_config(json!({(KEY): saved}));
    assert_eq!(layout(&restored), saved);
    assert!(!restored.main_tabs_changed());
    assert_eq!(restored.navigation_tabs.open_tabs[2].project_path.as_deref(), Some("/repo/a"));
    rename(&mut restored, Rename::Start("projects".into()));
    assert_eq!(restored.main_tabs.rename.as_ref().unwrap().value, "常用项目");
    rename(&mut restored, Rename::Changed("忽略".into()));
    rename(&mut restored, Rename::Cancel);
    assert_eq!(layout(&restored), saved);
    rename(&mut restored, Rename::Start("projects".into()));
    rename(&mut restored, Rename::Changed("  ".into()));
    rename(&mut restored, Rename::Save);
    assert_eq!(layout(&restored)[0], json!({"id": "projects"}));
    let _ = restored.update(Message::View(ViewMessage::TabClosed("project_/repo/a".into())));
    assert!(restored.main_tabs.aliases.is_empty());
}

#[test]
fn early_menu_open_merges_with_gateway_tabs_without_stealing_focus() {
    let mut app = App::new().0;
    let _ = app.update(Message::View(ViewMessage::OpenProjects));
    assert!(app.main_tabs.saved.is_none());
    let _ = app.update(Message::StartupAppConfigLoaded(Ok(json!({
        (KEY): ["/repo/b", {"id": "projects"}, {"id": "cron"}]
    }))));
    assert_eq!(app.navigation_tabs.screen, Screen::Projects);
    assert_eq!(layout(&app), json!([{"id": "projects"}, "/repo/b", {"id": "cron"}]));
    assert!(app.main_tabs.deferred.contains("cron"));
    let _ = app.update(Message::View(ViewMessage::TabSelected("cron".into())));
    assert!(!app.main_tabs.deferred.contains("cron"));
    assert!(app.agents_settings.loading);
    assert!(app.clear_main_tabs());
    assert!(app.main_tabs.saved.is_none());
    assert!(app.navigation_tabs.deferred_project_tabs.is_empty());
    assert_eq!(app.navigation_tabs.open_tabs.len(), 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn project_management_and_git_round_trip_in_display_order() {
    use crate::app::git_workbench;

    let mut app = App::new().0;
    app.apply_bootstrap_app_config(json!({(KEY): ["/repo/shiju"]}));
    let _ = app.update(Message::View(ViewMessage::OpenProjects));
    let _ = app.update(Message::GitWorkbench(git_workbench::Event::Open));
    let tabs = layout(&app);
    assert_eq!(tabs, json!(["/repo/shiju", {"id": "projects"}, {"id": "git_workbench"}]));
    let scope =
        crate::app::config::preferences_scope(&crate::app::config::gateway_client_endpoint());
    assert!(app.desktop_preference_edited(&scope, KEY));

    let mut restored = App::new().0;
    let _ = restored.update(Message::StartupAppConfigLoaded(Ok(json!({(KEY): tabs}))));
    assert_eq!(layout(&restored), tabs);
    assert_eq!(restored.navigation_tabs.screen, Screen::Home);
    assert!(!restored.desktop_preference_edited(&scope, KEY));
    let _ = restored.update(Message::View(ViewMessage::TabSelected(git_workbench::TAB_ID.into())));
    assert_eq!(restored.navigation_tabs.screen, Screen::GitWorkbench);
    assert!(!restored.desktop_preference_edited(&scope, KEY));
    let _ = restored.update(Message::View(ViewMessage::TabClosed(git_workbench::TAB_ID.into())));
    assert_eq!(layout(&restored), json!(["/repo/shiju", {"id": "projects"}]));
    assert!(restored.desktop_preference_edited(&scope, KEY));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn repeated_new_tabs_restore_without_saving_search_drafts() {
    use crate::app::resource_tabs::{Event, active_promoted, message};

    let mut app = App::new().0;
    app.apply_bootstrap_app_config(json!({(KEY): []}));
    let _ = app.update(message(Event::NewMain));
    let first = active_promoted(&app).unwrap();
    let _ = app.update(message(Event::AddressChanged(first, "unfinished search".into())));
    let _ = app.update(message(Event::NewMain));
    let saved = layout(&app);
    assert_eq!(saved, json!([{"resource": {"kind": "new"}}, {"resource": {"kind": "new"}}]));

    let mut restored = App::new().0;
    restored.apply_bootstrap_app_config(json!({(KEY): saved}));
    assert_eq!(layout(&restored), saved);
    let tabs = &restored.navigation_tabs.open_tabs;
    assert_ne!(tabs[1].id, tabs[2].id);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn promoted_resources_restore_in_place_and_only_load_on_selection() {
    use crate::app::resource_tabs;
    use gateway_desktop_settings::PROJECT_RESOURCE_TABS_PREF_KEY as PANEL;

    let mut app = App::new().0;
    let tabs = json!([
        "/repo", {"resource": {"kind": "file", "path": "src/lib.rs"}, "project_path": "/repo"},
        {"id": "projects"}, {"resource": {"kind": "terminal"}, "project_path": "/repo"},
        {"resource": {"kind": "browser", "url": "https://example.org/help"}, "project_path": "/repo"},
        {"resource": {"kind": "usage"}}
    ]);
    app.apply_bootstrap_app_config(json!({
        (KEY): tabs,
        (PANEL): {"/repo": [{"kind": "file", "path": "src/lib.rs"}]}
    }));
    assert_eq!(layout(&app), tabs);
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    assert!(app.navigation_tabs.standalone_preview_tabs.is_empty());
    assert!(app.terminal.resource_group().is_none());
    assert!(resource_tabs::browser_ids(&app).next().is_none());
    assert!(!app.main_tabs_changed());

    let file = app.navigation_tabs.open_tabs[2].id.clone();
    let _ = app.update(Message::View(ViewMessage::TabSelected(file)));
    assert_eq!(resource_tabs::active_file_path(&app), Some("/repo/src/lib.rs"));
    assert!(!resource_tabs::has_panel_tabs(&app));
    assert!(resource_tabs::browser_ids(&app).next().is_none());
    assert!(app.terminal.resource_group().is_none());
    let browser = app.navigation_tabs.open_tabs[5].id.clone();
    let _ = app.update(Message::View(ViewMessage::TabSelected(browser)));
    assert_eq!(resource_tabs::browser_ids(&app).count(), 1);
    assert_eq!(layout(&app), tabs);
}
