use super::*;
use crate::app::state::window_state::MainWindowState;

fn primary() -> Box<App> {
    let mut app = Box::new(App::new().0);
    app.register_window_ids(window::Id::unique(), None);
    app
}

#[test]
fn layout_round_trip_preserves_window_order_focus_and_aliases() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main-windows.json");
    let mut source = primary();
    source.restore_main_tabs(&json!({(KEY): ["/repo/a"]}));
    let other = window::Id::unique();
    source.insert_secondary_window(other, MainWindowState::new_default());
    source.swap_in_window(other);
    source.restore_main_tabs(&json!({(KEY): [{"tab":"/repo/b","alias":"B"}]}));
    source.window_size = (900., 600.);
    source.window_position = (-500., 40.);
    source.main_windows.recovery.file = Some(path.clone());
    source.save_window_layout();
    drop(source);

    let mut app = primary();
    let layout = app.read_window_layout(path.clone()).unwrap();
    app.restore_main_tabs(&json!({(KEY): ["/stale"]}));
    let _ = app.restore_window_layout(layout);
    let ids = app.main_windows.ordered_ids().to_vec();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[1], other);
    assert_eq!(app.main_windows.active_id(), Some(ids[1]));
    assert_eq!(app.window_size, (900., 600.));
    assert_eq!(app.window_position, (-500., 40.));
    assert_eq!(app.main_tabs.aliases["project_/repo/b"], "B");
    assert!(app.navigation_tabs.open_project_paths().eq(["/repo/b"]));
    app.remove_main_window(ids[1]);
    assert!(app.navigation_tabs.open_project_paths().eq(["/repo/a"]));
    app.save_window_layout();
    assert!(!path.exists());
}

#[test]
fn secondary_window_restores_its_own_focused_split() {
    use crate::app::resource_tabs::{Event, update};
    use iced::widget::pane_grid::Direction;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main-windows.json");
    let mut source = primary();
    source.restore_main_tabs(&json!({(KEY): [{"id": "knowledge"}]}));
    let other = window::Id::unique();
    source.insert_secondary_window(other, MainWindowState::new_default());
    source.swap_in_window(other);
    source.restore_main_tabs(&json!({(KEY): []}));
    let _ = update(&mut source, Event::NewMain);
    let first = source.navigation_tabs.active_tab_id.clone().unwrap();
    let _ = update(&mut source, Event::SplitMain(first, Direction::Up));
    let second = source.navigation_tabs.active_tab_id.clone().unwrap();
    let _ = update(&mut source, Event::NewSubtab(second));
    let saved = Layout::capture(&source).unwrap();
    write_json(&path, &saved).unwrap();
    drop(source);

    let mut app = primary();
    let layout = app.read_window_layout(path).unwrap();
    let _ = app.restore_window_layout(layout);
    let group = app.navigation_tabs.active_group().unwrap();
    assert_eq!(group.panes.grid.len(), 2);
    assert_eq!(group.focused(), app.navigation_tabs.open_tabs[3].id);
    let primary_id = app.main_windows.ordered_ids()[0];
    app.swap_in_window(primary_id);
    assert!(app.navigation_tabs.tab_groups.is_empty());
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
}

#[test]
fn damaged_or_outdated_layout_leaves_startup_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main-windows.json");
    std::fs::write(&path, b"{").unwrap();
    let mut app = primary();
    assert!(app.read_window_layout(path.clone()).is_none());
    let saved = json!({"tabs":["/repo/a"],"size":[900,600],"position":[50,60],"selected":0});
    write_json(&path, &json!({"active":2,"windows":[saved,saved]})).unwrap();
    assert!(app.read_window_layout(path.clone()).is_none());
    write_json(&path, &json!({"active":1,"windows":[saved,saved]})).unwrap();
    app.navigation_tabs.restore_project_tab("/manual");
    assert!(app.read_window_layout(path).is_none());
    assert!(app.navigation_tabs.open_project_paths().eq(["/manual"]));
}

#[test]
fn sessions_and_navigation_generations_belong_to_their_project_windows() {
    let mut app = primary();
    let first = app.main_window_id.unwrap();
    let second = window::Id::unique();
    app.insert_secondary_window(second, MainWindowState::new_default());
    for (id, session, generation) in [(first, "a", 4), (second, "b", 7)] {
        app.swap_in_window(id);
        app.navigation_tabs.restore_project_tab("/shared");
        app.navigation_tabs.active_tab_id = Some("project_/shared".into());
        app.session_state.active_session_id = Some(session.into());
        app.session_state.session_view_cache.navigation_generation = generation;
    }
    app.swap_in_window(first);
    assert_eq!(app.session_state.session_view_cache.navigation_generation, 4);
    let layout = Layout::capture(&app).unwrap();
    assert_eq!(layout.windows[0].session.as_deref(), Some("a"));
    assert_eq!(layout.windows[1].session.as_deref(), Some("b"));
    assert_eq!(layout.windows[1].selected, Some(0));
}
