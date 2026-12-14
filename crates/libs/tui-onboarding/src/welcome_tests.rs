use super::*;

#[test]
fn welcome_renders_vibewindow_copy_with_upstream_spacing() {
    let area = Rect::new(0, 0, 72, 2);
    let mut buf = Buffer::empty(area);
    let widget = WelcomeWidget::new();
    (&widget).render_ref(area, &mut buf);

    insta::assert_snapshot!(format!("{buf:?}"));
}

#[test]
fn welcome_renders_copied_generic_frame_at_upstream_breakpoint() {
    let area = Rect::new(0, 0, MIN_ANIMATION_WIDTH, MIN_ANIMATION_HEIGHT);
    let mut buf = Buffer::empty(area);
    let widget = WelcomeWidget::new();
    (&widget).render_ref(area, &mut buf);

    let rendered = format!("{buf:?}");
    assert!(rendered.contains("Welcome to ShiJu"));
    insta::assert_snapshot!(rendered);
}
