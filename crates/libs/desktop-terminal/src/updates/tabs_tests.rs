#[derive(PartialEq, Debug)]
enum FocusArea { None, Terminal }
struct TestApp {
    terminal: super::TerminalState,
    focus_area: FocusArea,
}
impl TestApp {
    fn new() -> (Self, ()) { (Self { terminal: Default::default(), focus_area: FocusArea::None }, ()) }
}
fn update(app: &mut TestApp, message: super::TerminalMessage) -> iced::Task<super::TerminalMessage> {
    let mut focused = app.focus_area == FocusArea::Terminal;
    let mut effects = Vec::new();
    let result = super::update(&mut app.terminal, &iced::Theme::Dark, None, &mut focused, &mut effects, message);
    app.focus_area = if focused { FocusArea::Terminal } else { FocusArea::None };
    result
}
// 验证终端标签选择、关闭、回收与上下文菜单状态。
// 测试夹具围绕目标分支构造可控状态；跨模块行为由对应集成测试负责。

use super::TerminalMessage;
use super::TerminalState;

fn test_app_with_blank_terminal() -> TestApp {
    let mut app = TestApp::new().0;
    app.terminal = TerminalState::default();
    app
}

// 编译接线：引用父模块符号，确保测试片段仍由真实模块包含。
// 该冒烟用例只承担接线职责，具体行为由同领域测试覆盖。
#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("tabs_tests"));
}

#[cfg(all(unix, not(target_arch = "wasm32")))]
#[test]
fn select_clears_context_menu_and_focuses_visible_terminal() {
    let mut app = test_app_with_blank_terminal();
    assert!(app.terminal.add_terminal(Some(std::env::temp_dir())));
    let id = app.terminal.tabs[0].id;
    app.terminal.height = 120.0;
    app.terminal.tab_context_menu_id = Some(7);
    app.terminal.tab_context_menu_pos = Some((12.0, 24.0));

    let _ = update(&mut app, TerminalMessage::Select(id));

    assert_eq!(app.terminal.tab_context_menu_id, None);
    assert_eq!(app.terminal.tab_context_menu_pos, None);
    assert_eq!(app.focus_area, FocusArea::Terminal);
    assert_eq!(app.terminal.active_id, Some(id));
    assert!(app.terminal.is_visible);
    assert_eq!(app.terminal.height, 200.0);
}

// 失败与边界：覆盖非法、缺失、过期或冲突场景的既定处理规则。
// 重点确认现有状态与错误反馈不会被意外的部分更新污染。
#[cfg(all(unix, not(target_arch = "wasm32")))]
#[test]
fn select_preserves_terminal_height_at_minimum_boundary() {
    let mut app = test_app_with_blank_terminal();
    assert!(app.terminal.add_terminal(Some(std::env::temp_dir())));
    let id = app.terminal.tabs[0].id;
    app.terminal.height = 160.0;

    let _ = update(&mut app, TerminalMessage::Select(id));

    assert_eq!(app.terminal.active_id, Some(id));
    assert!(app.terminal.is_visible);
    assert_eq!(app.terminal.height, 160.0);
    assert_eq!(app.focus_area, FocusArea::Terminal);
}

#[test]
fn close_preserves_only_terminal_and_clears_context_menu() {
    let mut app = test_app_with_blank_terminal();
    app.terminal.active_id = Some(9);
    app.terminal.tab_context_menu_id = Some(9);
    app.terminal.tab_context_menu_pos = Some((3.0, 4.0));

    let _ = update(&mut app, TerminalMessage::Close(9));

    assert_eq!(app.terminal.active_id, Some(9));
    assert!(app.terminal.tabs.is_empty());
    assert_eq!(app.terminal.tab_context_menu_id, None);
    assert_eq!(app.terminal.tab_context_menu_pos, None);
}

#[cfg(all(unix, not(target_arch = "wasm32")))]
#[test]
fn close_with_multiple_tabs_schedules_reap_after_retiring() {
    let mut app = test_app_with_blank_terminal();
    let tmp = tempfile::tempdir().expect("tempdir");
    assert!(app.terminal.add_terminal(Some(tmp.path().to_path_buf())));
    assert!(app.terminal.add_terminal(Some(tmp.path().to_path_buf())));
    let closed_id = app.terminal.tabs[0].id;

    let _task = update(&mut app, TerminalMessage::Close(closed_id));

    assert!(app.terminal.tabs.iter().all(|tab| tab.id != closed_id));
    assert!(app.terminal.has_retired());

    let _ = update(&mut app, TerminalMessage::ReapRetired);
    assert!(!app.terminal.has_retired());
}

#[cfg(all(unix, not(target_arch = "wasm32")))]
#[test]
fn closing_the_last_tab_in_the_active_group_replaces_it() {
    let mut app = test_app_with_blank_terminal();
    let directory = tempfile::tempdir().expect("tempdir");
    let cwd = directory.path().to_path_buf();
    assert!(app.terminal.add_terminal(Some(cwd.clone())));
    let parked_id = app.terminal.active_id.unwrap();
    assert!(app.terminal.new_group());
    assert!(app.terminal.add_terminal(Some(cwd)));
    let closed_id = app.terminal.active_id.unwrap();
    app.terminal.set_visible(true);

    let _ = update(&mut app, TerminalMessage::Close(closed_id));

    let replacement = app.terminal.active_id.unwrap();
    assert_ne!(replacement, closed_id);
    assert_ne!(replacement, parked_id);
    assert!(app.terminal.panes.is_visible_tab(replacement));
    assert!(app.terminal.tabs.iter().any(|tab| tab.id == parked_id));
    assert!(app.terminal.is_visible);
}

#[cfg(all(unix, not(target_arch = "wasm32")))]
#[test]
fn bulk_close_uses_the_clicked_pane_and_preserves_other_panes() {
    use crate::message::TabCloseScope;
    use iced::widget::pane_grid::Direction;

    let mut app = test_app_with_blank_terminal();
    let cwd = std::env::temp_dir();
    let left = app.terminal.panes.focused;
    assert!(app.terminal.add_terminal(Some(cwd.clone())));
    let first = app.terminal.active_id.unwrap();
    assert!(app.terminal.add_terminal(Some(cwd.clone())));
    let anchor = app.terminal.active_id.unwrap();
    app.terminal.split_terminal(left, Direction::Right, Some(cwd)).unwrap();
    let right = app.terminal.active_id.unwrap();

    let _ = update(&mut app, TerminalMessage::CloseTabs(anchor, TabCloseScope::Left));
    assert_eq!(app.terminal.panes.tabs_containing(anchor), [anchor]);
    assert!(app.terminal.tabs.iter().all(|tab| tab.id != first));
    assert_eq!(app.terminal.active_id, Some(right));

    let _ = update(&mut app, TerminalMessage::CloseTabs(anchor, TabCloseScope::All));
    assert_eq!(app.terminal.tabs.iter().map(|tab| tab.id).collect::<Vec<_>>(), [right]);
    assert_eq!(app.terminal.active_id, Some(right));
    assert_eq!(app.terminal.panes.grid.len(), 1);
}

// 状态转换：覆盖交互前后的字段同步、选择关系与清理规则。
// 连续操作仍需保持模块不变量，并清除已经失效的瞬态反馈。
#[cfg(all(unix, not(target_arch = "wasm32")))]
#[test]
fn tab_context_open_selects_terminal_and_records_anchor() {
    let mut app = test_app_with_blank_terminal();
    assert!(app.terminal.add_terminal(Some(std::env::temp_dir())));
    let id = app.terminal.tabs[0].id;

    let _ = update(&mut app, TerminalMessage::TabContextOpen(id, 18.5, 37.25));

    assert_eq!(app.focus_area, FocusArea::Terminal);
    assert_eq!(app.terminal.active_id, Some(id));
    assert!(app.terminal.is_visible);
    assert_eq!(app.terminal.tab_context_menu_id, Some(id));
    assert_eq!(app.terminal.tab_context_menu_pos, Some((18.5, 37.25)));
}

#[test]
fn tab_context_close_clears_id_and_anchor_without_changing_selection() {
    let mut app = test_app_with_blank_terminal();
    app.terminal.active_id = Some(31);
    app.terminal.tab_context_menu_id = Some(31);
    app.terminal.tab_context_menu_pos = Some((8.0, 16.0));

    let _ = update(&mut app, TerminalMessage::TabContextClose);

    assert_eq!(app.terminal.active_id, Some(31));
    assert_eq!(app.terminal.tab_context_menu_id, None);
    assert_eq!(app.terminal.tab_context_menu_pos, None);
}

// 失败与边界：覆盖非法、缺失、过期或冲突场景的既定处理规则。
// 重点确认现有状态与错误反馈不会被意外的部分更新污染。
#[test]
fn unrelated_message_is_ignored_without_mutating_terminal_state() {
    let mut app = test_app_with_blank_terminal();
    app.terminal.active_id = Some(5);
    app.terminal.tab_context_menu_id = Some(5);
    app.terminal.tab_context_menu_pos = Some((1.0, 2.0));

    let _ = update(&mut app, TerminalMessage::RenameCancel(5));

    assert_eq!(app.terminal.active_id, Some(5));
    assert_eq!(app.terminal.tab_context_menu_id, Some(5));
    assert_eq!(app.terminal.tab_context_menu_pos, Some((1.0, 2.0)));
}
