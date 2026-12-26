use super::*;
use iced::widget::pane_grid::Direction;

#[tokio::test(flavor = "multi_thread")]
async fn terminal_title_double_click_maximizes_and_restores_the_original_layout() {
    let mut h = Harness::new().await;
    let instance = h.app.routing.terminal.panes.instance.clone();
    let left = h.app.routing.terminal.panes.focused;
    let first = h.app.routing.terminal.active_id.unwrap();
    h.message(TerminalMessage::Split(instance.clone(), left, Direction::Right)).await;
    let right = h.app.routing.terminal.panes.focused;
    let second = h.app.routing.terminal.active_id.unwrap();
    let layout = format!("{:?}", h.app.routing.terminal.panes.grid.layout());

    h.click(Point::new(35.0, 291.0)).await;
    assert_eq!(h.app.routing.terminal.panes.grid.maximized(), None);
    assert_eq!(h.app.routing.terminal.active_id, Some(first));
    h.click(Point::new(35.0, 291.0)).await;
    assert_eq!(h.app.routing.terminal.panes.grid.maximized(), Some(left));
    assert_eq!(h.app.routing.terminal.active_id, Some(first));
    assert!(!h.app.routing.terminal.panes.is_visible_tab(second));
    send_terminal_input(&mut h, first, character_key("x"), Point::new(600.0, 360.0), b"x").await;

    h.click(Point::new(35.0, 291.0)).await;
    assert_eq!(h.app.routing.terminal.panes.grid.maximized(), Some(left));
    h.click(Point::new(35.0, 291.0)).await;
    assert_eq!(h.app.routing.terminal.panes.grid.maximized(), None);
    assert_eq!(format!("{:?}", h.app.routing.terminal.panes.grid.layout()), layout);

    h.click(Point::new(435.0, 291.0)).await;
    assert_eq!(h.app.routing.terminal.panes.grid.maximized(), None);
    h.click(Point::new(435.0, 291.0)).await;
    assert_eq!(h.app.routing.terminal.panes.grid.maximized(), Some(right));
    h.click(Point::new(35.0, 291.0)).await;
    assert_eq!(h.app.routing.terminal.panes.grid.maximized(), Some(right));
    h.click(Point::new(35.0, 291.0)).await;
    assert_eq!(h.app.routing.terminal.panes.grid.maximized(), None);

    h.message(TerminalMessage::TogglePaneMaximized(instance, right)).await;
    h.message(TerminalMessage::Close(second)).await;
    assert_eq!(h.app.routing.terminal.panes.grid.maximized(), None);
    assert!(h.app.routing.terminal.panes.is_visible_tab(first));
}

#[tokio::test(flavor = "multi_thread")]
async fn double_click_blank_strip_adds_one_terminal_to_the_clicked_pane() {
    let mut h = Harness::new().await;
    let instance = h.app.routing.terminal.panes.instance.clone();
    let left = h.app.routing.terminal.panes.focused;
    h.message(TerminalMessage::Split(instance, left, Direction::Right)).await;
    let right = h.app.routing.terminal.panes.focused;
    let blank = Point::new(180.0, 291.0);

    h.click(blank).await;
    assert_eq!(h.app.routing.terminal.panes.grid.get(left).unwrap().tabs.len(), 1);
    h.click(blank).await;
    let panes = &h.app.routing.terminal.panes;
    assert_eq!(panes.grid.get(left).unwrap().tabs.len(), 2);
    assert_eq!(panes.grid.get(right).unwrap().tabs.len(), 1);
    assert_eq!(panes.focused, left);
    assert_eq!(panes.grid.maximized(), None);
}
