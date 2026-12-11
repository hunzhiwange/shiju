//! 验证终端面板的标签管理、尺寸计算、显示状态和交互控件。
//!
//! 终端夹具构造不同可见性与标签数量，用于校验尺寸、选中项和关闭边界。

use super::support::{Routing, dispatch, view};
use crate::{Shell, TerminalTheme};
type TerminalState = crate::TerminalState<Shell>;
use iced::advanced::renderer::Headless;
use iced::advanced::{Layout, layout, widget::Tree};
use iced::{Font, Pixels, Size, Theme};

fn test_app() -> Routing {
    Routing::new()
}

fn blank_terminal(is_visible: bool) -> TerminalState {
    TerminalState::blank_with_settings(
        is_visible,
        Shell::Bash,
        TerminalTheme::System,
        "JetBrains Mono".to_string(),
        13.0,
        200.0,
    )
}

// Keep real host updates for pane drag, docking and terminal selection contracts.

#[cfg(not(target_arch = "wasm32"))]
struct DragPanel {
    app: Routing,
    renderer: iced::Renderer,
    cache: iced_runtime::user_interface::Cache,
}

#[cfg(not(target_arch = "wasm32"))]
impl DragPanel {
    const SIZE: Size = Size::new(800.0, 400.0);

    async fn new() -> Self {
        let mut app = test_app();
        app.terminal = blank_terminal(true);
        assert!(app.terminal.add_terminal(None));
        Self {
            app,
            renderer: <iced::Renderer as Headless>::new(
                Font::DEFAULT,
                Pixels(16.0),
                Some("tiny-skia"),
            )
            .await
            .expect("tiny-skia renderer"),
            cache: Default::default(),
        }
    }

    fn split(
        &mut self,
        pane: iced::widget::pane_grid::Pane,
        direction: iced::widget::pane_grid::Direction,
    ) -> iced::widget::pane_grid::Pane {
        self.app.terminal.split_terminal(pane, direction, None).unwrap();
        self.app.terminal.panes.focused
    }

    fn bounds(&mut self, pane: iced::widget::pane_grid::Pane) -> iced::Rectangle {
        let index = self.app.terminal.panes.grid.iter().position(|(id, _)| *id == pane).unwrap();
        let mut view = view(&self.app);
        let mut tree = Tree::new(view.as_widget());
        let node = view.as_widget_mut().layout(
            &mut tree,
            &self.renderer,
            &layout::Limits::new(Size::ZERO, Self::SIZE),
        );
        Layout::new(&node)
            .children()
            .next()
            .unwrap()
            .children()
            .next()
            .unwrap()
            .children()
            .nth(index)
            .unwrap()
            .bounds()
    }

    fn event(&mut self, event: iced::mouse::Event, point: iced::Point) {
        use iced_runtime::user_interface::UserInterface;

        let mut ui = UserInterface::build(
            view(&self.app),
            Self::SIZE,
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        let mut messages = Vec::new();
        let _ = ui.update(
            &[iced::Event::Mouse(event)],
            iced::mouse::Cursor::Available(point),
            &mut self.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        );
        for theme in [Theme::Light, Theme::Dark] {
            ui.draw(
                &mut self.renderer,
                &theme,
                &iced::advanced::renderer::Style { text_color: theme.palette().text },
                iced::mouse::Cursor::Available(point),
            );
        }
        self.cache = ui.into_cache();
        for message in messages {
            dispatch(&mut self.app, message);
        }
    }

    fn drag(&mut self, from: iced::Point, to: iced::Point) {
        use iced::mouse::{Button, Event};

        self.event(Event::ButtonPressed(Button::Left), from);
        self.event(Event::CursorMoved { position: to }, to);
        self.event(Event::ButtonReleased(Button::Left), to);
    }

    fn tab_title(&mut self, pane: iced::widget::pane_grid::Pane) -> iced::Point {
        let bounds = self.bounds(pane);
        iced::Point::new(bounds.x + 40.0, bounds.y + 14.0)
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn terminal_drag_divider_resizes_nested_panes() {
    use iced::Point;
    use iced::widget::pane_grid::Direction;

    let mut panel = DragPanel::new().await;
    let first = panel.app.terminal.panes.focused;
    let right = panel.split(first, Direction::Right);
    let bottom = panel.split(first, Direction::Down);

    let before = panel.bounds(first);
    let vertical = (before.width + panel.bounds(right).x) / 2.0;
    panel.drag(Point::new(vertical + 3.0, 100.0), Point::new(500.0, 100.0));
    let wider = panel.bounds(first);
    eprintln!("vertical divider {vertical}, first pane {before:?} -> {wider:?}");
    assert!(wider.width > before.width + 90.0);
    assert_eq!(panel.bounds(bottom).width, wider.width);

    let horizontal = (wider.height + panel.bounds(bottom).y) / 2.0;
    panel.drag(Point::new(100.0, horizontal - 3.0), Point::new(100.0, 390.0));
    let taller = panel.bounds(first);
    let lower = panel.bounds(bottom);
    eprintln!("horizontal divider {horizontal}, panes {taller:?} and {lower:?}");
    assert!(taller.height > wider.height + 100.0);
    assert!(lower.height <= 10.0);
    assert_eq!(panel.bounds(right).height, DragPanel::SIZE.height);

    let point = Point::new(100.0, 120.0);
    panel.event(iced::mouse::Event::CursorMoved { position: point }, point);
    assert_eq!(panel.bounds(first), taller);
    assert!(!panel.app.terminal.is_dragging);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn terminal_drag_onto_a_header_swaps_only_the_two_tabs_even_at_the_grid_edge() {
    use iced::Point;

    let mut panel = DragPanel::new().await;
    let pane = panel.app.terminal.panes.focused;
    let first = panel.app.terminal.active_id.unwrap();
    assert!(panel.app.terminal.add_terminal(None));
    let middle = panel.app.terminal.active_id.unwrap();
    assert!(panel.app.terminal.add_terminal(None));
    let last = panel.app.terminal.active_id.unwrap();
    for tab in &mut panel.app.terminal.tabs {
        tab.default_title = false;
        tab.title = tab.id.to_string();
    }

    // At 92 px per tab, this lands in the last tab's close slot and the grid's top edge.
    let title = panel.tab_title(pane);
    panel.drag(title, Point::new(263.0, 12.0));
    assert_eq!(panel.app.terminal.panes.grid.len(), 1);
    assert_eq!(panel.app.terminal.panes.tabs_containing(first), [last, middle, first]);
    assert_eq!(panel.app.terminal.active_id, Some(first));

    // Returning to the pressed tab or releasing in the empty strip must not create a split.
    panel.drag(title, Point::new(12.0, 14.0));
    panel.drag(title, Point::new(500.0, 14.0));
    assert_eq!(panel.app.terminal.panes.grid.len(), 1);
    assert_eq!(panel.app.terminal.panes.tabs_containing(first), [last, middle, first]);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn terminal_drag_between_headers_preserves_existing_split_and_focuses_moved_tab() {
    use iced::widget::pane_grid::Direction;

    let mut panel = DragPanel::new().await;
    let upper = panel.app.terminal.panes.focused;
    let first = panel.app.terminal.active_id.unwrap();
    let lower = panel.split(upper, Direction::Down);
    let second = panel.app.terminal.active_id.unwrap();
    let bounds = [panel.bounds(upper), panel.bounds(lower)];
    let from = panel.tab_title(upper);
    let to = panel.tab_title(lower);
    panel.drag(from, to);

    assert_eq!([panel.bounds(upper), panel.bounds(lower)], bounds);
    let panes = &panel.app.terminal.panes;
    assert_eq!(panes.grid.len(), 2);
    assert_eq!(panes.grid.get(upper).unwrap().tabs, [second]);
    assert_eq!(panes.grid.get(upper).unwrap().active_id, Some(second));
    assert_eq!(panes.grid.get(lower).unwrap().tabs, [first]);
    assert_eq!(panes.focused, lower);
    assert_eq!(panel.app.terminal.active_id, Some(first));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn terminal_context_menu_moves_one_slot_in_each_direction() {
    use iced::Point;
    use iced::mouse::{Button, Event};

    let mut panel = DragPanel::new().await;
    let pane = panel.app.terminal.panes.focused;
    let first = panel.app.terminal.active_id.unwrap();
    assert!(panel.app.terminal.add_terminal(None));
    let second = panel.app.terminal.active_id.unwrap();
    assert!(panel.app.terminal.add_terminal(None));
    let third = panel.app.terminal.active_id.unwrap();

    // Move right and move left are the third and second rows, following Rename.
    for (x, offset, expected) in [
        (40.0, 83.0, [second, first, third]),
        (135.0, 53.0, [first, second, third]),
    ] {
        let title = Point::new(x, 14.0);
        panel.event(Event::CursorMoved { position: title }, title);
        panel.event(Event::ButtonPressed(Button::Right), title);
        assert_eq!(panel.app.terminal.tab_context_menu_id, Some(first));
        let item = Point::new(x + 24.0, title.y + offset);
        panel.event(Event::ButtonPressed(Button::Left), item);
        panel.event(Event::ButtonReleased(Button::Left), item);
        assert_eq!(panel.app.terminal.tab_context_menu_id, None);
        assert_eq!(panel.app.terminal.panes.grid.get(pane).unwrap().tabs, expected);
        assert_eq!(panel.app.terminal.active_id, Some(first));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn terminal_drag_moves_only_the_pressed_tab_without_capturing_terminal_selection() {
    use iced::Point;
    use iced::widget::pane_grid::Direction;

    let mut panel = DragPanel::new().await;
    let first = panel.app.terminal.panes.focused;
    let first_tab = panel.app.terminal.active_id.unwrap();
    let right = panel.split(first, Direction::Right);
    let right_tab = panel.app.terminal.active_id.unwrap();
    let bottom = panel.split(first, Direction::Down);
    panel.app.terminal.tabs[0].default_title = false;
    panel.app.terminal.tabs[0].title = "开发环境的长终端标签".repeat(15);
    assert!(panel.app.terminal.add_terminal_to_pane(first, None));
    let dragged_tab = panel.app.terminal.active_id.unwrap();
    assert!(panel.app.terminal.select_terminal(first_tab));

    let before = panel.bounds(first);
    let target = panel.bounds(right);
    let title = Point::new(before.x + 300.0, before.y + 14.0);
    panel.drag(title, target.center());
    assert_eq!(panel.bounds(first), before);
    assert_eq!(panel.bounds(right), target);
    assert_eq!(panel.app.terminal.panes.grid.get(first).unwrap().tabs, [first_tab]);
    assert_eq!(panel.app.terminal.panes.grid.get(right).unwrap().tabs, [right_tab, dragged_tab]);
    assert_eq!(panel.app.terminal.active_id, Some(dragged_tab));

    let title = Point::new(target.x + 135.0, target.y + 14.0);
    panel.drag(title, Point::new(100.0, 300.0));
    let moved = panel.app.terminal.panes.focused;
    assert_ne!(moved, right);
    assert_eq!(panel.app.terminal.panes.grid.get(right).unwrap().tabs, [right_tab]);
    assert_eq!(panel.app.terminal.panes.grid.get(moved).unwrap().tabs, [dragged_tab]);
    let docked = panel.bounds(moved);
    assert!(docked.x < panel.bounds(bottom).x);
    assert_eq!(docked.y, panel.bounds(bottom).y);

    let title = panel.tab_title(moved);
    panel.drag(title, Point::new(798.0, 250.0));
    let edge = panel.bounds(moved);
    assert_eq!(edge.height, DragPanel::SIZE.height);
    assert_eq!(edge.x + edge.width, DragPanel::SIZE.width);

    let title = panel.tab_title(moved);
    panel.drag(title, Point::new(900.0, 350.0));
    assert_eq!(panel.bounds(moved), edge);
    panel.drag(title, Point::new(799.0, 250.0));
    assert_eq!(panel.bounds(moved), edge);

    // Clicking the title still activates the tab. Dragging inside the terminal selects text.
    panel.drag(title, title);
    assert_eq!(panel.app.terminal.panes.focused, moved);
    assert_eq!(panel.bounds(moved), edge);
    use iced::mouse::{Button, Event};
    panel.event(Event::ButtonPressed(Button::Left), Point::new(edge.x + 45.0, 54.0));
    let inside = Point::new(edge.x + 120.0, 74.0);
    panel.event(Event::CursorMoved { position: inside }, inside);
    let other_pane = Point::new(100.0, 80.0);
    panel.event(Event::CursorMoved { position: other_pane }, other_pane);
    panel.event(Event::ButtonReleased(Button::Left), inside);
    assert_eq!(panel.bounds(moved), edge);
    let tab = panel.app.terminal.tabs.iter().find(|tab| tab.id == dragged_tab).unwrap();
    assert!(tab.term.has_selection(), "terminal body should still process mouse selection");
}
