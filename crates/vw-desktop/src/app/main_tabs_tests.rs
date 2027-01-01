use super::*;
use crate::app::message::ViewMessage;
use desktop_navigation::panel::tabs::TabCloseScope;

fn layout(app: &App) -> Value {
    json!(snapshot(app))
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn grouped_tabs_restore_nested_splits_focus_and_ratios_with_fresh_ids() {
    use crate::app::resource_tabs::{Event, update};
    use desktop_ui_controls::tab_panes::GridAction;
    use iced::widget::pane_grid::{Direction, ResizeEvent};

    let mut app = App::new().0;
    app.restore_main_tabs(&json!({(KEY): []}));
    let selected = |app: &App| app.navigation_tabs.active_tab_id.clone().unwrap();
    let _ = update(&mut app, Event::NewMain);
    let first = selected(&app);
    let _ = update(&mut app, Event::NewSubtab(first.clone()));
    let _ = update(&mut app, Event::SplitMain(first, Direction::Left));
    let left = selected(&app);
    let _ = update(&mut app, Event::SplitMain(left, Direction::Down));
    let bottom = selected(&app);
    let _ = update(&mut app, Event::NewMain);
    let other = selected(&app);
    let _ = update(&mut app, Event::NewSubtab(other));
    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(bottom.clone()))));
    let _ = app.main_tabs_changed();
    let group = app.navigation_tabs.active_group().unwrap();
    let instance = group.panes.instance.clone();
    let focused = group.panes.focused;
    let size = iced::Size::new(1024., 768.);
    let splits = group.panes.grid.layout().split_regions(0., 0., size);
    for (&split, ratio) in splits.keys().zip([0.32, 0.61]) {
        let resize = GridAction::ResizePane(ResizeEvent { split, ratio });
        let _ = update(&mut app, Event::PaneGrid(instance.clone(), resize));
        assert!(app.main_tabs_changed());
    }
    let zoom = GridAction::TogglePaneMaximized(focused);
    let _ = update(&mut app, Event::PaneGrid(instance, zoom));
    assert!(app.main_tabs_changed());
    let saved = Value::Object(tab_preferences(&app));

    let mut restored = App::new().0;
    let _ = update(&mut restored, Event::NewMain);
    let discard = selected(&restored);
    let _ = restored.update(Message::View(Box::new(ViewMessage::TabClosed(discard))));
    restored.restore_main_tabs(&saved);
    let _ = restored.sync_tab_preferences();
    assert_ne!(selected(&restored), bottom);
    assert_eq!(restored.navigation_tabs.tab_groups.len(), 2);
    let group = restored.navigation_tabs.active_group().unwrap();
    assert_eq!(group.focused(), selected(&restored));
    assert_eq!(group.panes.grid.len(), 3);
    assert_eq!(group.panes.grid.maximized(), Some(group.panes.focused));
    assert_eq!(Value::Object(tab_preferences(&restored)), saved);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn split_chat_histories_and_project_session_keep_their_own_slots() {
    use crate::app::models::{ChatMessage, ChatRole};
    use crate::app::resource_tabs::{Event, active_promoted, update};
    use iced::widget::{pane_grid::Direction, text_editor::Content};

    let mut app = App::new().0;
    app.restore_main_tabs(&json!({(KEY): []}));
    app.navigation_tabs.screen = Screen::Project;
    let _ = app.navigation_tabs.begin_project("/workspace/one");
    app.session_state.active_session_id = Some("project-session".into());
    for (direction, session) in [(Direction::Right, "left-chat"), (Direction::Down, "bottom-chat")] {
        let source = app.navigation_tabs.active_tab_id.clone().unwrap();
        let _ = update(&mut app, Event::SplitMain(source, direction));
        let id = active_promoted(&app).unwrap();
        let _ = update(&mut app, Event::OpenChat(id));
        app.session_state.active_session_id = Some(session.into());
        app.current_session_runtime_mut().input_editor = Content::with_text("unsent draft");
        app.chat_view.chat = vec![ChatMessage {
            role: ChatRole::Assistant,
            content: format!("private message {session}"),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        }];
    }
    let _ = app.sync_tab_preferences();
    assert!(app.main_tabs.parked_chats.contains_key("left-chat"));
    assert!(app.main_tabs.parked_chats.contains_key("project-session"));
    assert_eq!(app.chat_view.chat[0].content, "private message bottom-chat");
    let saved = Value::Object(tab_preferences(&app));
    assert!(!saved.to_string().contains("private message"));
    assert!(!saved.to_string().contains("unsent draft"));
    assert_eq!(saved[LAYOUT]["sessions"], json!([
        [0, "project-session"], [1, "left-chat"], [2, "bottom-chat"]
    ]));
    let mut restored = App::new().0;
    restored.restore_main_tabs(&saved);
    let _ = restored.sync_tab_preferences();
    assert_eq!(restored.main_tabs.active_chat, active_promoted(&restored));
    assert!(restored.main_tabs.parked_chats.contains_key("left-chat"));
    assert_eq!(Value::Object(tab_preferences(&restored)), saved);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn skipped_tab_does_not_shift_group_members_or_selection() {
    use crate::app::resource_tabs::{Event, update};
    use iced::widget::pane_grid::Direction;

    let mut app = App::new().0;
    app.restore_main_tabs(&json!({(KEY): []}));
    let _ = update(&mut app, Event::NewMain);
    let first = app.navigation_tabs.active_tab_id.clone().unwrap();
    let _ = update(&mut app, Event::NewSubtab(first.clone()));
    let _ = update(&mut app, Event::SplitMain(first, Direction::Right));
    let mut saved = Value::Object(tab_preferences(&app));
    saved[KEY][0] = json!({"id": "unavailable_page"});

    let mut restored = App::new().0;
    restored.restore_main_tabs(&saved);
    let _ = restored.sync_tab_preferences();
    let nav = &restored.navigation_tabs;
    let group = nav.active_group().unwrap();
    assert_eq!(group.panes.grid.len(), 2);
    assert_eq!(group.header(), nav.open_tabs[1].id);
    assert_eq!(group.focused(), nav.open_tabs[2].id);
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
    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected("projects".into()))));
    assert_eq!(app.navigation_tabs.screen, Screen::Projects);
    assert!(!app.knowledge.loading_status);
    let _ = app.update(Message::View(Box::new(ViewMessage::TabClosed("projects".into()))));
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);
    assert!(app.knowledge.loading_status);
    assert_eq!(
        layout(&app),
        json!([
            "/repo/a", {"id": "task_board", "project_path": "/repo/b"}, {"id": "knowledge"}
        ])
    );
    let _ =
        app.update(Message::View(Box::new(ViewMessage::CloseTabs("knowledge".into(), TabCloseScope::All))));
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
        let _ = app.update(Message::View(Box::new(ViewMessage::RenameTab(event))));
    };
    rename(&mut app, Rename::Start("home".into()));
    assert!(app.main_tabs.rename.is_none());
    for (id, name) in [("projects", "  常用项目  "), ("project_/repo/a", "工作目录")] {
        rename(&mut app, Rename::Start(id.into()));
        rename(&mut app, Rename::Changed(name.into()));
        rename(&mut app, Rename::Save);
    }
    let _ =
        app.update(Message::View(Box::new(ViewMessage::MoveTab("projects".into(), "project_/repo/a".into()))));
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
    let _ = restored.update(Message::View(Box::new(ViewMessage::TabClosed("project_/repo/a".into()))));
    assert!(restored.main_tabs.aliases.is_empty());
}

#[test]
fn early_menu_open_merges_with_gateway_tabs_without_stealing_focus() {
    let mut app = App::new().0;
    let _ = app.update(Message::View(Box::new(ViewMessage::OpenProjects)));
    assert!(app.main_tabs.saved.is_none());
    let _ = app.update(Message::StartupAppConfigLoaded(Ok(Box::new(json!({
        (KEY): ["/repo/b", {"id": "projects"}, {"id": "cron"}]
    })))));
    assert_eq!(app.navigation_tabs.screen, Screen::Projects);
    assert_eq!(layout(&app), json!([{"id": "projects"}, "/repo/b", {"id": "cron"}]));
    assert!(app.main_tabs.deferred.contains("cron"));
    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected("cron".into()))));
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
    use crate::app::git_workbench::{Event, Tab};

    let mut app = App::new().0;
    app.apply_bootstrap_app_config(json!({(KEY): ["/repo/shiju"]}));
    let _ = app.update(Message::View(Box::new(ViewMessage::OpenProjects)));
    for tab in [Tab::Combined, Tab::Changes, Tab::Files, Tab::Combined] {
        let _ = app.update(Message::GitWorkbench(Box::new(Event::Open(tab))));
        assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some(tab.id()));
    }
    let tabs = layout(&app);
    assert_eq!(tabs, json!([
        "/repo/shiju", {"id": "projects"}, {"id": "git_workbench"},
        {"id": "git_changes"}, {"id": "file_tree"}
    ]));
    let scope =
        crate::app::config::preferences_scope(&crate::app::config::gateway_client_endpoint());
    assert!(app.desktop_preference_edited(&scope, KEY));

    let mut restored = App::new().0;
    let _ = restored.update(Message::StartupAppConfigLoaded(Ok(Box::new(json!({(KEY): tabs})))));
    assert_eq!(layout(&restored), tabs);
    assert_eq!(restored.navigation_tabs.screen, Screen::Home);
    assert!(!restored.desktop_preference_edited(&scope, KEY));
    for tab in Tab::ALL {
        let _ = restored.update(Message::View(Box::new(ViewMessage::TabSelected(tab.id().into()))));
        assert_eq!(restored.navigation_tabs.screen, Screen::GitWorkbench);
    }
    assert!(!restored.desktop_preference_edited(&scope, KEY));
    for tab in Tab::ALL {
        let _ = restored.update(Message::View(Box::new(ViewMessage::TabClosed(tab.id().into()))));
    }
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
        {"resource": {"kind": "usage"}},
        {"resource": {"kind": "chat"}, "project_path": "/repo"}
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
    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(file))));
    assert_eq!(resource_tabs::active_file_path(&app), Some("/repo/src/lib.rs"));
    assert!(!resource_tabs::has_panel_tabs(&app));
    assert!(resource_tabs::browser_ids(&app).next().is_none());
    assert!(app.terminal.resource_group().is_none());
    let browser = app.navigation_tabs.open_tabs[5].id.clone();
    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(browser))));
    assert_eq!(resource_tabs::browser_ids(&app).count(), 1);
    assert_eq!(layout(&app), tabs);
}
