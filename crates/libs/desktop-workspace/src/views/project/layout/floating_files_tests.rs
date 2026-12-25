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

#[test]
fn panel_width_bounds_clamps_within_available_space_and_max_cap() {
    assert_eq!(panel_width_bounds(1000.0, 286.0), (286.0, 130.0, 600.0));
    assert_eq!(panel_width_bounds(1000.0, 80.0), (130.0, 130.0, 600.0));
    assert_eq!(panel_width_bounds(1000.0, 900.0), (600.0, 130.0, 600.0));
    assert_eq!(panel_width_bounds(520.0, 286.0), (286.0, 130.0, 496.0));
    assert_eq!(panel_width_bounds(520.0, 560.0), (496.0, 130.0, 496.0));
    assert_eq!(panel_width_bounds(120.0, 286.0), (96.0, 96.0, 96.0));
    assert_eq!(panel_width_bounds(10.0, 286.0), (0.0, 0.0, 0.0));
}

#[test]
fn resize_bounds_straddle_inner_panel_edge_without_entering_content_area() {
    let bounds = Rectangle { x: 240.0, y: 40.0, width: 280.0, height: 500.0 };
    let right_panel_edge = resize_bounds(bounds, false);
    assert_eq!(right_panel_edge.x, 236.0);
    assert_eq!(right_panel_edge.x + right_panel_edge.width, 245.0);
    assert!(right_panel_edge.x + right_panel_edge.width < bounds.x + 6.0);

    let left_panel_edge = resize_bounds(bounds, true);
    assert_eq!(left_panel_edge.x, 515.0);
    assert_eq!(left_panel_edge.x + left_panel_edge.width, 524.0);
    assert!(left_panel_edge.x > bounds.x + bounds.width - 6.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn open_floating_panel_resize_edge_shows_cursor_and_starts_drag() {
    use iced::advanced::{clipboard, renderer::Headless, widget::Tree};
    use iced::widget::Space;
    use iced::{Font, Pixels};

    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia renderer");
    let viewport = Rectangle::with_size(Size::new(520.0, 400.0));

    for (left, edge_x) in [(false, 238.0), (true, 288.0)] {
        let mut element = view(
            Space::new().width(Length::Fill).height(Length::Fill).into(),
            Space::new().width(Length::Fill).height(Length::Fill).into(),
            286.0,
            left,
            true,
            false,
            |width, min_width, max_width| (width, min_width, max_width),
        );
        let mut tree = Tree::new(element.as_widget());
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, viewport.size()),
        );
        let layout = Layout::new(&node);
        let cursor = mouse::Cursor::Available(Point::new(edge_x, 180.0));
        assert_eq!(
            element.as_widget().mouse_interaction(&tree, layout, cursor, &viewport, &renderer),
            mouse::Interaction::ResizingHorizontally,
        );

        let mut messages = Vec::new();
        let mut shell = Shell::new(&mut messages);
        element.as_widget_mut().update(
            &mut tree,
            &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            layout,
            cursor,
            &renderer,
            &mut clipboard::Null,
            &mut shell,
            &viewport,
        );
        assert!(shell.is_event_captured());
        assert_eq!(messages, vec![(286.0, 130.0, 496.0)]);
    }

    let mut resizing_element = view(
        Space::new().width(Length::Fill).height(Length::Fill).into(),
        Space::new().width(Length::Fill).height(Length::Fill).into(),
        286.0,
        false,
        false,
        true,
        |width, min_width, max_width| (width, min_width, max_width),
    );
    let mut tree = Tree::new(resizing_element.as_widget());
    let node = resizing_element.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, viewport.size()),
    );
    let layout = Layout::new(&node);
    let outside_cursor = mouse::Cursor::Available(Point::new(10.0, 180.0));
    assert_eq!(
        resizing_element.as_widget().mouse_interaction(
            &tree,
            layout,
            outside_cursor,
            &viewport,
            &renderer,
        ),
        mouse::Interaction::ResizingHorizontally,
    );
}
