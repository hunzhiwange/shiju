use crate::{Shell, TerminalState, TerminalTheme};
use iced::widget::pane_grid::{Axis, Direction, Edge, Node, Target};
use iced_term::{BackendCommand, Command};
use std::time::{Duration, Instant};

fn new_state() -> TerminalState<Shell> {
    TerminalState::blank_with_settings(
        true,
        Shell::Bash,
        TerminalTheme::System,
        "JetBrains Mono".into(),
        15.0,
        200.0,
    )
}

#[test]
fn project_workspace_persists_panel_visibility_without_tabs() {
    let project = tempfile::tempdir().unwrap();
    let snapshot = project.path().join("terminals.json");
    let mut original = new_state();
    original.save_workspace(&snapshot).unwrap();

    let mut opened = new_state();
    opened.set_visible(false);
    assert!(opened.restore_workspace(&snapshot, project.path()).unwrap());
    assert!(opened.is_visible);
    assert!(opened.tabs.is_empty());
    opened.set_visible(false);
    opened.save_workspace(&snapshot).unwrap();

    let mut closed = new_state();
    assert!(closed.restore_workspace(&snapshot, project.path()).unwrap());
    assert!(!closed.is_visible);
    assert!(closed.tabs.is_empty());
}

#[test]
fn project_workspace_restores_split_tabs_and_last_directories() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().canonicalize().unwrap();
    let snapshot = project.join("terminals.json");
    let changed_dir = project.join("changed");
    let removed_dir = project.join("removed");
    std::fs::create_dir(&changed_dir).unwrap();
    std::fs::create_dir(&removed_dir).unwrap();

    let mut original = new_state();
    assert!(original.add_terminal(Some(project.clone())));
    let first_pane = original.panes.focused;
    let first_id = original.active_id.unwrap();
    original.tabs[0].title = "My shell".into();
    original.tabs[0].default_title = false;
    let _ = original.tabs[0]
        .term
        .handle(Command::ProxyToBackend(BackendCommand::Write(b"cd ./changed\r".to_vec())));
    let deadline = Instant::now() + Duration::from_secs(5);
    while original.tabs[0].term.working_directory().as_ref() != Some(&changed_dir) {
        assert!(Instant::now() < deadline, "shell did not change directories");
        std::thread::sleep(Duration::from_millis(20));
    }

    assert!(original.add_terminal_to_pane(first_pane, Some(project.clone())));
    let second_id = original.active_id.unwrap();
    original.split_terminal(first_pane, Direction::Right, Some(removed_dir.clone())).unwrap();
    let split_tab_id = original.active_id.unwrap();
    let Node::Split { id, .. } = original.panes.grid.layout() else {
        panic!("expected two panes");
    };
    let split = *id;
    original.panes.grid.resize(split, 0.37);
    assert!(original.panes.dock_tab(first_pane, second_id, Target::Edge(Edge::Bottom)));
    let Node::Split { id, axis: Axis::Horizontal, .. } = original.panes.grid.layout() else {
        panic!("expected the dragged tab below the original split");
    };
    original.panes.grid.resize(*id, 0.63);
    assert!(original.select_terminal(first_id));
    original.height = 276.0;
    original.save_workspace(&snapshot).unwrap();
    drop(original);
    let mut legacy: serde_json::Value = super::read_json(&snapshot).unwrap().unwrap();
    legacy.as_object_mut().unwrap().remove("active_group");
    super::write_json(&snapshot, &legacy).unwrap();
    std::fs::remove_dir(&removed_dir).unwrap();

    let mut restored = new_state();
    assert!(restored.restore_workspace(&snapshot, &project).unwrap());
    assert_eq!(restored.active_id, Some(first_id));
    assert_eq!(restored.height, 276.0);
    assert_eq!(restored.tabs[0].title, "My shell");
    assert!(!restored.tabs[0].default_title);
    assert_eq!(restored.tabs[0].term.working_directory(), Some(changed_dir));
    assert_eq!(restored.tabs[2].term.working_directory(), Some(project));

    let grid = &restored.panes.grid;
    let Node::Split { axis, ratio, a, b, .. } = grid.layout() else {
        panic!("expected restored split");
    };
    assert_eq!((*axis, *ratio), (Axis::Horizontal, 0.63));
    let (Node::Split { axis, ratio, a, b, .. }, Node::Pane(bottom)) = (&**a, &**b) else {
        panic!("expected a nested split above the dragged tab");
    };
    assert_eq!((*axis, *ratio), (Axis::Vertical, 0.37));
    let (Node::Pane(first), Node::Pane(right)) = (&**a, &**b) else {
        panic!("expected restored left and right panes");
    };
    assert_eq!(restored.panes.focused, *first);
    assert_eq!(grid.get(*first).unwrap().tabs, [first_id]);
    assert_eq!(grid.get(*right).unwrap().tabs, [split_tab_id]);
    assert_eq!(grid.get(*bottom).unwrap().tabs, [second_id]);
}

#[test]
fn group_moves_preserve_other_surfaces_and_restore_display_order() {
    let temp = tempfile::tempdir().unwrap();
    let snapshot = temp.path().join("groups.json");
    let mut state = new_state();
    assert!(state.new_group());
    state.bind_active_group_to_resource(42);
    assert!(state.select_group(1));
    assert!(state.new_group());
    assert!(state.new_group());
    let instance = state.panes.instance.clone();
    state.group_menu = Some((1, iced::Point::ORIGIN));
    assert!(state.move_group(1, 4));
    assert_eq!(state.group_menu, None);
    assert!(!state.move_group(4, 2));
    assert!(!state.move_group(2, 1));
    assert!(!state.move_group(4, 99));
    assert!(!state.move_group(4, 4));
    assert_eq!(state.group_order, [3, 2, 4, 1]);
    assert_eq!(state.group_ids_for_resource(None).collect::<Vec<_>>(), [3, 4, 1]);
    assert_eq!(state.active_group(), 4);
    assert_eq!(state.panes.instance, instance);
    assert!(state.close_group(4));
    assert_eq!(state.active_group(), 1);
    assert!(state.move_group(1, 3));
    assert_eq!(state.group_order, [1, 2, 3]);
    assert!(state.move_group(3, 1));
    state.save_workspace(&snapshot).unwrap();

    let mut restored = new_state();
    assert!(restored.restore_workspace(&snapshot, temp.path()).unwrap());
    assert_eq!(restored.group_order, [3, 2, 1]);
    assert_eq!(restored.active_group(), 1);
    assert!(restored.close_groups(2, crate::message::TabCloseScope::Left));
    assert_eq!(restored.group_order, [2, 1]);
}

#[test]
fn saved_group_order_ignores_stale_or_repeated_ids_and_supports_legacy_layouts() {
    let live = [3, 1, 2];
    assert_eq!(crate::group_order::restore(&[], live.into_iter()), [1, 2, 3]);
    assert_eq!(crate::group_order::restore(&[3, 3, 7], live.into_iter()), [3, 1, 2]);
}

#[test]
fn project_workspace_restores_active_and_parked_groups() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().canonicalize().unwrap();
    let snapshot = project.join("groups.json");
    let mut original = new_state();

    assert!(original.add_terminal(Some(project.clone())));
    let first_id = original.active_id.unwrap();
    original.split_terminal(original.panes.focused, Direction::Right, Some(project.clone())).unwrap();
    assert!(original.new_group());
    assert!(original.ensure_default_terminal(Some(project.clone())));
    let second_group_tab = original.active_id.unwrap();
    original.rename_group(1, "  Backend  ");
    original.rename_group(2, "Worker");
    original.set_fullscreen(true);
    original.save_workspace(&snapshot).unwrap();
    drop(original);

    let mut restored = new_state();
    assert!(restored.restore_workspace(&snapshot, &project).unwrap());
    assert_eq!(restored.groups().collect::<Vec<_>>(), [(1, false), (2, true)]);
    assert_eq!(restored.active_id, Some(second_group_tab));
    assert_eq!(restored.group_name(1), Some("Backend"));
    assert_eq!(restored.group_name(2), Some("Worker"));
    assert!(restored.is_fullscreen);
    assert_eq!(restored.panes.grid.len(), 1);
    assert!(restored.select_group(1));
    assert_eq!(restored.panes.grid.len(), 2);
    assert!(restored.select_terminal(first_id));
    assert!(restored.close_group(2));
    assert_eq!(restored.group_name(2), None);
    assert_eq!(restored.tabs.len(), 2);
    assert_eq!(restored.groups().collect::<Vec<_>>(), [(1, true)]);
}

#[test]
fn duplicate_group_clones_split_panes_custom_titles_and_inserts_adjacent_group() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().canonicalize().unwrap();
    let mut state = new_state();

    assert!(state.add_terminal(Some(project.clone())));
    let first_tab = state.active_id.unwrap();
    if let Some(tab) = state.tabs.iter_mut().find(|tab| tab.id == first_tab) {
        tab.title = "主终端".into();
        tab.default_title = false;
    }
    state.split_terminal(state.panes.focused, Direction::Right, Some(project.clone())).unwrap();
    let split_tab = state.active_id.unwrap();
    state.rename_group(1, "Backend");

    assert!(state.new_group());
    assert!(state.ensure_default_terminal(Some(project.clone())));
    state.rename_group(2, "Worker");

    assert!(state.duplicate_group(1, Some(project)));
    assert_eq!(state.groups().collect::<Vec<_>>(), [(1, false), (3, true), (2, false)]);
    assert_eq!(state.group_name(3), Some("Backend"));
    assert_eq!(state.panes.grid.len(), 2);
    let duplicated_ids: Vec<u64> = state
        .panes
        .grid
        .iter()
        .flat_map(|(_, pane)| pane.tabs.iter().copied())
        .collect();
    assert_eq!(duplicated_ids.len(), 2);
    assert!(!duplicated_ids.contains(&first_tab));
    assert!(!duplicated_ids.contains(&split_tab));
    assert!(
        duplicated_ids
            .iter()
            .filter_map(|id| state.tabs.iter().find(|tab| tab.id == *id))
            .any(|tab| tab.title == "主终端" && !tab.default_title)
    );
}

#[test]
fn hidden_workspace_defers_shells_and_preserves_groups_until_opened() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().canonicalize().unwrap();
    let snapshot = project.join("hidden.json");
    let mut original = new_state();
    assert!(original.add_terminal(Some(project.clone())));
    assert!(original.new_group());
    assert!(original.add_terminal(Some(project.clone())));
    original.rename_group(2, "Worker");
    let active = original.active_id;
    original.set_visible(false);
    original.save_workspace(&snapshot).unwrap();
    drop(original);

    let before = std::fs::read(&snapshot).unwrap();
    let mut restored = new_state();
    assert!(restored.restore_workspace(&snapshot, &project).unwrap());
    assert!(restored.tabs.is_empty());
    assert!(!restored.needs_workspace_checkpoint());
    restored.reap_inactive();
    restored.save_workspace(&snapshot).unwrap();
    assert_eq!(std::fs::read(&snapshot).unwrap(), before);

    restored.set_visible(true);
    assert_eq!(restored.active_group(), 2);
    assert_eq!(restored.group_name(2), Some("Worker"));
    assert_eq!(restored.active_id, active);
    assert_eq!(restored.tabs.len(), 2);
    restored.set_visible(false);
    restored.set_visible(true);
    assert_eq!(restored.tabs.len(), 2);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn inactive_project_reaps_only_exited_shells_without_a_subscription() {
    let mut state = new_state();
    assert!(state.add_terminal(None));
    let live = state.active_id;
    let exited = state.add_terminal_with_command("done".into(), None, "exit 0".into()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while state.tabs.iter().any(|tab| tab.id == exited) {
        state.reap_inactive();
        assert!(Instant::now() < deadline, "terminal exit was not observed");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(state.tabs.len(), 1);
    assert_eq!(state.active_id, live);
    assert!(!state.has_retired());
}
