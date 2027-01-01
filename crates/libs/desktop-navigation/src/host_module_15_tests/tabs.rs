use crate::panel::tabs as domain;
use crate::{components::top_bar::types::AppTab, ui_types::Screen};
fn test_app() -> domain::State {
    domain::State {
        apps_search_query: String::new(),
        home_recent_project_search: None,
        home_recent_project_menu: None,
        project_path: None,
        project_preview_tabs: Default::default(),
        preview_tabs: Vec::new(),
        standalone_preview_tabs: Vec::new(),
        standalone_preview_active_path: None,
        project_preview_active_path: Default::default(),
        active_preview_path: None,
        screen: Screen::Home,
        active_tab_id: Some("home".into()),
        preview_tab_menu_path: None,
        preview_tab_menu_pos: None,
        home_apps_bar_scroll_x: 0.0,
        home_apps_bar_scroll_id: iced::widget::Id::new("home_apps_bar"),
        open_tabs: vec![tab("home", Screen::Home, None)],
        deferred_project_tabs: Default::default(),
        tab_groups: Vec::new(),
        hovered_tab_id: None,
    }
}
fn tab(id: &str, screen: Screen, project_path: Option<&str>) -> AppTab {
    AppTab {
        id: id.into(),
        title: id.into(),
        screen,
        project_path: project_path.map(str::to_owned),
    }
}
fn update(state: &mut domain::State, message: domain::Message) -> iced::Task<()> {
    domain::update(state, &mut false, &mut crate::panel::settings::State::default(), message).task
}
fn assert_scroll_offset(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < f32::EPSILON);
}
#[test]
fn home_apps_bar_scroll_messages_update_and_clamp_offsets() {
    let mut app = test_app();

    let _ = update(&mut app, domain::Message::HomeAppsBarScrollChanged(0.6));
    assert_scroll_offset(app.home_apps_bar_scroll_x, 0.6);

    let _ = update(&mut app, domain::Message::HomeAppsBarPrev);
    assert_scroll_offset(app.home_apps_bar_scroll_x, 0.35);

    let _ = update(&mut app, domain::Message::HomeAppsBarNext);
    assert_scroll_offset(app.home_apps_bar_scroll_x, 0.6);

    app.home_apps_bar_scroll_x = 0.1;
    let _ = update(&mut app, domain::Message::HomeAppsBarPrev);
    assert_scroll_offset(app.home_apps_bar_scroll_x, 0.0);

    app.home_apps_bar_scroll_x = 0.9;
    let _ = update(&mut app, domain::Message::HomeAppsBarNext);
    assert_scroll_offset(app.home_apps_bar_scroll_x, 1.0);
}

#[test]
fn tab_hovered_tracks_and_clears_hover() {
    let mut app = test_app();

    let _ = update(&mut app, domain::Message::TabHovered(Some("project".to_string())));
    assert_eq!(app.hovered_tab_id.as_deref(), Some("project"));

    let _ = update(&mut app, domain::Message::TabHovered(None));
    assert_eq!(app.hovered_tab_id, None);
}

#[test]
fn tab_selected_home_archives_previous_project_preview() {
    let mut app = test_app();
    app.screen = Screen::Project;
    app.project_path = Some("/project-a".to_string());
    app.active_preview_path = Some("/project-a/README.md".to_string());
    app.preview_tab_menu_path = Some("/project-a/README.md".to_string());

    let _ = update(&mut app, domain::Message::TabSelected("home".to_string()));

    assert_eq!(app.screen, Screen::Home);
    assert_eq!(app.active_tab_id.as_deref(), Some("home"));
    assert_eq!(app.project_path, None);
    assert_eq!(app.active_preview_path, None);
    assert_eq!(
        app.project_preview_active_path.get("/project-a"),
        Some(&Some("/project-a/README.md".to_string()))
    );
    assert_eq!(app.preview_tab_menu_path, None);
}

#[test]
fn tab_selected_project_restores_cached_preview_state() {
    let mut app = test_app();
    app.open_tabs.push(tab("project-b", Screen::Project, Some("/project-b")));
    app.project_preview_tabs.insert("/project-b".to_string(), Vec::new());
    app.project_preview_active_path
        .insert("/project-b".to_string(), Some("/project-b/src/lib.rs".to_string()));

    let _ = update(&mut app, domain::Message::TabSelected("project-b".to_string()));

    assert_eq!(app.screen, Screen::Project);
    assert_eq!(app.active_tab_id.as_deref(), Some("project-b"));
    assert_eq!(app.project_path.as_deref(), Some("/project-b"));
    assert_eq!(app.active_preview_path.as_deref(), Some("/project-b/src/lib.rs"));
    assert!(!app.project_preview_tabs.contains_key("/project-b"));
    assert!(!app.project_preview_active_path.contains_key("/project-b"));
}

#[test]
fn tab_selected_unknown_id_preserves_current_project_preview_state() {
    let mut app = test_app();
    app.screen = Screen::Project;
    app.project_path = Some("/project-a".to_string());
    app.active_preview_path = Some("/project-a/src/main.rs".to_string());

    let _ = update(&mut app, domain::Message::TabSelected("missing".to_string()));

    assert_eq!(app.screen, Screen::Project);
    assert_eq!(app.active_tab_id.as_deref(), Some("missing"));
    assert_eq!(app.project_path.as_deref(), Some("/project-a"));
    assert_eq!(app.active_preview_path.as_deref(), Some("/project-a/src/main.rs"));
    assert!(!app.project_preview_tabs.contains_key("/project-a"));
    assert!(!app.project_preview_active_path.contains_key("/project-a"));
}

#[test]
fn tab_selected_same_project_changes_screen_without_losing_preview_state() {
    let mut app = test_app();
    app.open_tabs.push(tab("preview", Screen::Preview, Some("/project-a")));
    app.screen = Screen::Project;
    app.project_path = Some("/project-a".to_string());
    app.active_preview_path = Some("/project-a/src/main.rs".to_string());

    let _ = update(&mut app, domain::Message::TabSelected("preview".to_string()));

    assert_eq!(app.screen, Screen::Preview);
    assert_eq!(app.active_tab_id.as_deref(), Some("preview"));
    assert_eq!(app.project_path.as_deref(), Some("/project-a"));
    assert_eq!(app.active_preview_path.as_deref(), Some("/project-a/src/main.rs"));
    assert!(!app.project_preview_tabs.contains_key("/project-a"));
    assert!(!app.project_preview_active_path.contains_key("/project-a"));
}

#[test]
fn move_tab_preserves_fixed_slots_selection_and_project_state() {
    let mut app = test_app();
    app.open_tabs.extend([
        tab("a", Screen::Project, Some("/a")),
        tab("find:1", Screen::Home, None),
        tab("b", Screen::Project, Some("/b")),
        tab("c", Screen::Project, Some("/c")),
    ]);
    let _ = update(&mut app, domain::Message::TabSelected("b".into()));
    let original = app.open_tabs.clone();
    let move_to = |from: &str, to: &str| domain::Message::MoveTab(from.into(), to.into());
    let _ = update(&mut app, move_to("a", "c"));
    assert_eq!(
        app.open_tabs.iter().map(|tab| tab.id.as_str()).collect::<Vec<_>>(),
        ["home", "b", "find:1", "c", "a"]
    );
    assert_eq!(app.active_tab_id.as_deref(), Some("b"));
    assert_eq!(app.project_path.as_deref(), Some("/b"));
    let _ = update(&mut app, move_to("a", "b"));
    for (id, target) in [("home", "a"), ("a", "home"), ("b", "find:1"), ("a", "gone")] {
        let _ = update(&mut app, move_to(id, target));
    }
    assert_eq!(app.open_tabs, original);
}

#[test]
fn tab_closed_inactive_removes_only_requested_tab() {
    let mut app = test_app();
    app.open_tabs.push(tab("projects", Screen::Projects, None));

    let _ = update(&mut app, domain::Message::TabClosed("projects".to_string()));

    assert_eq!(app.open_tabs.len(), 1);
    assert_eq!(app.open_tabs[0].id, "home");
    assert_eq!(app.active_tab_id.as_deref(), Some("home"));
    assert_eq!(app.screen, Screen::Home);
}

#[test]
fn tab_closed_missing_id_preserves_tab_selection() {
    let mut app = test_app();

    let _ = update(&mut app, domain::Message::TabClosed("missing".to_string()));

    assert_eq!(app.open_tabs.len(), 1);
    assert_eq!(app.open_tabs[0].id, "home");
    assert_eq!(app.active_tab_id.as_deref(), Some("home"));
    assert_eq!(app.screen, Screen::Home);
}

#[test]
fn bulk_close_uses_main_tab_order_and_preserves_home_and_find_tabs() {
    for (scope, remaining, active) in [
        (domain::TabCloseScope::Left, &["home", "target", "right", "find:internal"][..], "right"),
        (domain::TabCloseScope::Right, &["home", "left", "target", "find:internal"][..], "target"),
        (domain::TabCloseScope::All, &["home", "find:internal"][..], "home"),
    ] {
        let mut app = test_app();
        app.open_tabs.extend([
            tab("left", Screen::Projects, None),
            tab("target", Screen::Project, Some("/target")),
            tab("right", Screen::Project, Some("/right")),
            tab("find:internal", Screen::Project, Some("/right")),
        ]);
        app.active_tab_id = Some("right".into());
        app.project_path = Some("/right".into());
        app.screen = Screen::Project;

        let _ = update(&mut app, domain::Message::CloseTabs("target".into(), scope));

        assert_eq!(app.open_tabs.iter().map(|tab| tab.id.as_str()).collect::<Vec<_>>(), remaining);
        assert_eq!(app.active_tab_id.as_deref(), Some(active));
    }
}

#[test]
fn tab_closed_active_project_falls_back_home_and_archives_preview() {
    let mut app = test_app();
    app.open_tabs.push(tab("project-a", Screen::Project, Some("/project-a")));
    app.active_tab_id = Some("project-a".to_string());
    app.screen = Screen::Project;
    app.project_path = Some("/project-a".to_string());
    app.active_preview_path = Some("/project-a/src/main.rs".to_string());
    app.preview_tab_menu_path = Some("/project-a/src/main.rs".to_string());

    let _ = update(&mut app, domain::Message::TabClosed("project-a".to_string()));

    assert_eq!(app.open_tabs.len(), 1);
    assert_eq!(app.active_tab_id.as_deref(), Some("home"));
    assert_eq!(app.screen, Screen::Home);
    assert_eq!(app.project_path, None);
    assert_eq!(app.active_preview_path, None);
    assert_eq!(
        app.project_preview_active_path.get("/project-a"),
        Some(&Some("/project-a/src/main.rs".to_string()))
    );
    assert_eq!(app.preview_tab_menu_path, None);
}

#[test]
fn tab_closed_active_tab_on_same_project_preserves_preview_state() {
    let mut app = test_app();
    app.open_tabs = vec![
        tab("project-summary", Screen::Project, Some("/project-a")),
        tab("project-preview", Screen::Preview, Some("/project-a")),
    ];
    app.active_tab_id = Some("project-preview".to_string());
    app.screen = Screen::Preview;
    app.project_path = Some("/project-a".to_string());
    app.active_preview_path = Some("/project-a/src/main.rs".to_string());

    let _ = update(&mut app, domain::Message::TabClosed("project-preview".to_string()));

    assert_eq!(app.open_tabs.len(), 1);
    assert_eq!(app.active_tab_id.as_deref(), Some("project-summary"));
    assert_eq!(app.screen, Screen::Project);
    assert_eq!(app.project_path.as_deref(), Some("/project-a"));
    assert_eq!(app.active_preview_path.as_deref(), Some("/project-a/src/main.rs"));
    assert!(!app.project_preview_tabs.contains_key("/project-a"));
    assert!(!app.project_preview_active_path.contains_key("/project-a"));
}

#[test]
fn tab_closed_active_project_switches_to_last_project_and_restores_preview() {
    let mut app = test_app();
    app.open_tabs = vec![
        tab("project-b", Screen::Project, Some("/project-b")),
        tab("project-a", Screen::Project, Some("/project-a")),
    ];
    app.active_tab_id = Some("project-a".to_string());
    app.screen = Screen::Project;
    app.project_path = Some("/project-a".to_string());
    app.active_preview_path = Some("/project-a/src/main.rs".to_string());
    app.project_preview_active_path
        .insert("/project-b".to_string(), Some("/project-b/src/lib.rs".to_string()));

    let _ = update(&mut app, domain::Message::TabClosed("project-a".to_string()));

    assert_eq!(app.open_tabs.len(), 1);
    assert_eq!(app.active_tab_id.as_deref(), Some("project-b"));
    assert_eq!(app.screen, Screen::Project);
    assert_eq!(app.project_path.as_deref(), Some("/project-b"));
    assert_eq!(app.active_preview_path.as_deref(), Some("/project-b/src/lib.rs"));
    assert_eq!(
        app.project_preview_active_path.get("/project-a"),
        Some(&Some("/project-a/src/main.rs".to_string()))
    );
}

#[test]
fn tab_closed_last_tab_falls_back_to_unselected_home_screen() {
    let mut app = test_app();
    app.open_tabs = vec![tab("projects", Screen::Projects, None)];
    app.active_tab_id = Some("projects".to_string());
    app.screen = Screen::Projects;

    let _ = update(&mut app, domain::Message::TabClosed("projects".to_string()));

    assert!(app.open_tabs.is_empty());
    assert_eq!(app.active_tab_id, None);
    assert_eq!(app.screen, Screen::Home);
}

#[test]
fn tab_group_splits_the_requested_pane_in_all_four_directions() {
    use iced::widget::pane_grid::{Direction, ResizeEvent};

    for direction in [Direction::Left, Direction::Right, Direction::Up, Direction::Down] {
        let mut app = test_app();
        app.open_tabs.extend(["a", "b", "c"].map(|id| tab(id, Screen::Project, None)));
        assert!(!app.add_subtab("home", "a".into(), Some(direction)));
        assert!(app.add_subtab("a", "b".into(), Some(Direction::Right)));
        assert!(app.add_subtab("b", "c".into(), Some(direction)));
        let _ = update(&mut app, domain::Message::TabSelected("c".into()));
        let group = app.tab_group("a").unwrap();
        assert_eq!(group.focused(), "c");
        let size = iced::Size::new(800.0, 600.0);
        let regions = group.panes.grid.layout().pane_regions(0.0, 0.0, size);
        let bounds = |id| {
            let pane = group.panes.owner(group.key(id).unwrap()).unwrap();
            regions[&pane]
        };
        assert_eq!(bounds("a").width, 400.0);
        let (old, new) = (bounds("b"), bounds("c"));
        match direction {
            Direction::Left => assert_eq!(new.x + new.width, old.x),
            Direction::Right => assert_eq!(old.x + old.width, new.x),
            Direction::Up => assert_eq!(new.y + new.height, old.y),
            Direction::Down => assert_eq!(old.y + old.height, new.y),
        }
        let splits = group.panes.grid.layout().split_regions(0.0, 0.0, size);
        let split = *splits.keys().next().unwrap();
        let instance = group.panes.instance.clone();
        let resize = desktop_ui_controls::tab_panes::GridAction::ResizePane(ResizeEvent { split, ratio: 0.3 });
        let _ = app.update_group(&instance, resize);
        let resized = app.tab_group("a").unwrap().panes.grid.layout().pane_regions(0.0, 0.0, size);
        assert_ne!(resized, regions);
        assert_eq!(app.detach_pane("c").as_deref(), Some("b"));
        assert_eq!(app.group_selection("a"), "b");
        assert_eq!(app.detach_pane("a").as_deref(), Some("b"));
        assert!(app.tab_groups.is_empty());
        assert_eq!(app.open_tabs[1].id, "b");
    }
}

#[test]
fn moving_and_bulk_closing_use_group_headers_even_when_panes_are_not_adjacent() {
    let mut app = test_app();
    app.open_tabs.extend(["a", "b", "a2", "c", "b2"].map(|id| tab(id, Screen::Project, None)));
    let split = iced::widget::pane_grid::Direction::Down;
    assert!(app.add_subtab("a", "a2".into(), Some(split)));
    assert!(app.add_subtab("b", "b2".into(), Some(split)));
    let _ = update(&mut app, domain::Message::TabSelected("a2".into()));
    let _ = update(&mut app, domain::Message::MoveTab("a".into(), "c".into()));
    let _ = update(&mut app, domain::Message::CloseTabs("c".into(), domain::TabCloseScope::Right));
    assert_eq!(
        app.open_tabs.iter().map(|tab| tab.id.as_str()).collect::<Vec<_>>(),
        ["home", "b", "c", "b2"]
    );
    assert_eq!(app.active_tab_id.as_deref(), Some("c"));
    let _ = update(&mut app, domain::Message::TabClosed("c".into()));
    assert_eq!(app.active_tab_id.as_deref(), Some("b2"));
    let _ = update(&mut app, domain::Message::TabClosed("b".into()));
    assert_eq!(app.open_tabs.len(), 1);
    assert!(app.tab_groups.is_empty());
}

#[test]
fn subtabs_swap_merge_split_and_restore_without_changing_the_group_header() {
    use desktop_ui_controls::tab_panes::GridAction::*;
    use iced::widget::pane_grid::{Direction, Edge, Region, Target};

    let mut app = test_app();
    app.open_tabs.extend(["a", "b", "c", "d"].map(|id| tab(id, Screen::Project, None)));
    assert!(app.add_subtab("a", "b".into(), None));
    assert!(app.add_subtab("b", "c".into(), Some(Direction::Right)));
    let _ = update(&mut app, domain::Message::TabSelected("c".into()));
    let group = app.active_group().unwrap();
    let instance = group.panes.instance.clone();
    let [a, b, c] = ["a", "b", "c"].map(|id| group.key(id).unwrap());
    let left = group.panes.owner(a).unwrap();
    let right = group.panes.owner(c).unwrap();
    assert_eq!(group.panes.tabs_containing(a), [a, b]);
    assert_eq!(group.visible_tabs().collect::<Vec<_>>(), ["b", "c"]);

    let apply = |app: &mut domain::State, action| {
        let selected = app.update_group(&instance, action).unwrap();
        let _ = update(app, domain::Message::TabSelected(selected));
    };
    apply(&mut app, SwapTabs(a, b));
    assert_eq!(app.active_group().unwrap().panes.tabs_containing(a), [b, a]);
    apply(&mut app, SwapTabs(a, c));
    let group = app.active_group().unwrap();
    assert_eq!(group.panes.tabs_containing(c), [b, c]);
    assert_eq!(group.selected(right), Some("a"));
    assert_eq!(group.header(), "a");
    let original = format!("{:?}", group.panes.grid.layout());
    apply(&mut app, TogglePaneMaximized(left));
    assert_eq!(app.active_group().unwrap().visible_tabs().collect::<Vec<_>>(), ["c"]);
    assert!(app.update_group(&instance, SwapTabs(a, c)).is_none());
    apply(&mut app, TogglePaneMaximized(left));
    assert_eq!(format!("{:?}", app.active_group().unwrap().panes.grid.layout()), original);
    apply(&mut app, DockTab(right, a, Target::Pane(left, Region::Center)));
    let group = app.active_group().unwrap();
    assert_eq!(group.panes.grid.len(), 1);
    assert_eq!(group.panes.tabs_containing(a), [b, c, a]);
    assert_eq!(group.focused(), "a");
    apply(&mut app, DockTab(left, b, Target::Pane(left, Region::Edge(Edge::Bottom))));
    assert_eq!(app.active_group().unwrap().panes.grid.len(), 2);
    assert_eq!(app.active_group().unwrap().focused(), "b");
    assert!(app.update_group(&iced::widget::Id::unique(), SwapTabs(a, b)).is_none());
    let _ = update(&mut app, domain::Message::TabSelected("d".into()));
    assert!(app.update_group(&instance, SwapTabs(a, b)).is_none());
    let _ = update(&mut app, domain::Message::TabClosed("a".into()));
    assert_eq!(app.open_tabs.len(), 2);
    assert!(app.tab_groups.is_empty());
}
