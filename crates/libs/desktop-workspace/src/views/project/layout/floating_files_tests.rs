use super::*;

#[test]
fn only_the_button_area_opens_a_closed_panel_and_returning_reverses_collapse() {
    let mut motion = Motion::new(false);
    let now = Instant::now();
    motion.update(now, false, true, false);
    assert!(!motion.open.value());
    motion.update(now, true, true, false);
    assert!(motion.open.value());

    let left = now + Duration::from_millis(250);
    motion.update(left, false, false, false);
    let deadline = motion.close_at.unwrap();
    assert!(deadline > left);
    motion.update(deadline, false, false, false);
    assert!(!motion.open.value());
    motion.update(deadline + Duration::from_millis(60), false, true, false);
    assert!(motion.open.value());
}

#[test]
fn menu_outside_panel_cancels_pending_close_until_dismissed() {
    let mut motion = Motion::new(true);
    let mut state = InteractionState::default();
    let now = Instant::now();
    motion.update(now, false, false, false);
    let deadline = motion.close_at.unwrap();
    state.file_tree_menu_path = Some("src".into());
    motion.update(deadline, false, false, interacting(&state));
    assert!(motion.open.value());
    assert!(motion.close_at.is_none());

    state.file_tree_menu_path = None;
    motion.update(deadline, false, false, interacting(&state));
    let next = motion.close_at.unwrap();
    assert!(next > deadline);
    motion.update(next, false, false, false);
    assert!(!motion.open.value());
}

#[test]
fn trigger_and_reveal_follow_the_file_tree_edge_without_covering_the_top_bar() {
    let bounds = Rectangle { x: 30.0, y: 60.0, width: 260.0, height: 600.0 };
    for left in [false, true] {
        let button = button_bounds(bounds, left);
        assert_eq!(button.center_y(), bounds.center_y());
        assert_eq!(button.center_x(), if left { 54.0 } else { 266.0 });
        let cursor = |y| mouse::Cursor::Available(iced::Point::new(button.center_x(), y));
        assert!(near_button(bounds, left, cursor(bounds.center_y() + 22.0)));
        assert!(!near_button(bounds, left, cursor(bounds.y + 15.0)));
        assert!(!near_button(bounds, !left, cursor(bounds.center_y())));
        assert_eq!(reveal(bounds, left, 0.0), button);
        assert_eq!(reveal(bounds, left, 0.5).center_y(), bounds.center_y());
        assert_eq!(reveal(bounds, left, 1.0), bounds);
    }
}
