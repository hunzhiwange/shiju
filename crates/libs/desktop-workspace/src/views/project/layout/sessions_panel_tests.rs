use iced::advanced::renderer::Headless;
use iced::advanced::{Layout, layout, mouse, renderer, widget::Tree};
use iced::{Font, Length, Pixels, Rectangle, Size, Theme};

use super::{
    project_sessions_panel_container, project_sessions_panel_container_style,
    project_sessions_panel_width,
};

#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("sessions_panel_tests"));
}

#[test]
fn project_sessions_panel_container_uses_scaled_available_width() {
    let element = project_sessions_panel_container::<()>(
        iced::widget::text("sessions").into(),
        320.0,
        80.0,
        0.5,
        12.0,
    );
    let size = element.as_widget().size();

    assert_eq!(size.width, Length::Fixed(120.0));
    assert_eq!(size.height, Length::Fill);
}

#[test]
fn project_sessions_panel_container_clamps_negative_width_to_zero() {
    let element = project_sessions_panel_container::<()>(
        iced::widget::text("sessions").into(),
        80.0,
        120.0,
        1.25,
        8.0,
    );
    let size = element.as_widget().size();

    assert_eq!(size.width, Length::Fixed(0.0));
    assert_eq!(size.height, Length::Fill);
}

#[tokio::test(flavor = "multi_thread")]
async fn project_sessions_panel_container_draws_captured_style() {
    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let mut element = project_sessions_panel_container::<()>(
        iced::widget::text("sessions").into(),
        320.0,
        80.0,
        0.5,
        12.0,
    );

    draw_element(&mut element, &mut renderer, &Theme::Dark);
}

#[test]
fn project_sessions_panel_width_scales_available_width() {
    let width = project_sessions_panel_width(420.0, 60.0, 0.25);

    assert_eq!(width, 90.0);
}

#[test]
fn project_sessions_panel_width_clamps_negative_available_width() {
    let width = project_sessions_panel_width(60.0, 420.0, 0.25);

    assert_eq!(width, 0.0);
}

#[test]
fn project_sessions_panel_width_clamps_negative_scaled_width() {
    let width = project_sessions_panel_width(420.0, 60.0, -0.25);

    assert_eq!(width, 0.0);
}

#[test]
fn project_sessions_panel_container_style_uses_corner_radius() {
    let style = project_sessions_panel_container_style(&Theme::Dark, 12.0);

    assert_eq!(style.border.width, 1.0);
    assert_eq!(style.border.radius.top_left, 16.0);
}

#[test]
fn project_sessions_panel_container_style_uses_hairline_without_outer_shadow() {
    let style = project_sessions_panel_container_style(&Theme::Light, 8.0);

    assert_eq!(style.border.radius.top_left, 12.0);
    assert_eq!(style.border.width, 1.0);
    assert!(style.border.color.a > 0.04 && style.border.color.a <= 0.12);
    assert_eq!(style.shadow, iced::Shadow::default());
}

fn draw_element(element: &mut iced::Element<'_, ()>, renderer: &mut iced::Renderer, theme: &Theme) {
    let bounds = Size::new(320.0, 600.0);
    let limits = layout::Limits::new(Size::ZERO, bounds);
    let mut tree = Tree::new(element.as_widget());
    let node = element.as_widget_mut().layout(&mut tree, renderer, &limits);
    let viewport = Rectangle::with_size(bounds);

    element.as_widget().draw(
        &tree,
        renderer,
        theme,
        &renderer::Style::default(),
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &viewport,
    );
}
