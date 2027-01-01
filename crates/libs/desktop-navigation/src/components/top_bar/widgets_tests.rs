use desktop_assets::assets::Icon;
use desktop_ui_controls::glass::{GlassStyle, VisualQualityMode, resolve_glass_tokens};
use iced::widget::svg;
use iced::widget::tooltip::Position as TooltipPosition;
use iced::widget::{button, text};
use iced::{Background, Color, Element, Length, Theme};

use super::Message;
use super::widgets::{
    color_with_alpha, icon_button, icon_svg, icon_svg_interactive_style, icon_svg_style,
    icon_toggle_button, icon_toggle_button_opt, icon_toggle_button_style, icon_tooltip_glass_style,
    icon_tooltip_style, menu_button_style, menu_container, menu_container_glass_style,
    menu_container_style, menu_container_with_glass, menu_item_button_style, menu_separator,
    menu_separator_style, workspace_mode_button_style,
};

fn assert_size(element: &Element<'_, Message>, width: Length, height: Length) {
    let size = element.as_widget().size();

    assert_eq!(size.width, width);
    assert_eq!(size.height, height);
}

fn background_color(background: Option<Background>) -> Color {
    match background {
        Some(Background::Color(color)) => color,
        other => panic!("expected color background, got {other:?}"),
    }
}

#[test]
fn color_with_alpha_preserves_rgb_and_replaces_alpha() {
    let color = Color { r: 0.2, g: 0.4, b: 0.6, a: 0.8 };

    assert_eq!(color_with_alpha(color, 0.35), Color { a: 0.35, ..color });
}

#[test]
fn color_with_alpha_accepts_transparent_and_opaque_boundaries() {
    let color = Color::from_rgb(0.1, 0.3, 0.5);

    assert_eq!(color_with_alpha(color, 0.0), Color { a: 0.0, ..color });
    assert_eq!(color_with_alpha(color, 1.0), Color { a: 1.0, ..color });
}

#[test]
fn color_with_alpha_preserves_out_of_range_alpha_without_clamping() {
    let color = Color::from_rgb(0.1, 0.3, 0.5);

    assert_eq!(color_with_alpha(color, -0.25).a, -0.25);
    assert_eq!(color_with_alpha(color, 1.25).a, 1.25);
}

#[test]
fn icon_svg_uses_compact_toolbar_size() {
    let element: Element<'_, Message> = icon_svg(Icon::Gear).into();

    assert_size(&element, Length::Fixed(14.0), Length::Fixed(14.0));
}

#[test]
fn icon_svg_style_distinguishes_enabled_and_disabled() {
    let theme = Theme::Dark;

    assert_eq!(icon_svg_style(&theme, true).color, Some(theme.palette().text));
    assert_eq!(icon_svg_style(&theme, false).color, Some(theme.palette().text.scale_alpha(0.35)));
}

#[test]
fn icon_svg_interactive_style_dims_idle_icons_and_lifts_on_hover_or_active() {
    let theme = Theme::Dark;
    let text = theme.palette().text;

    assert_eq!(
        icon_svg_interactive_style(&theme, svg::Status::Idle, true, false).color,
        Some(text.scale_alpha(0.72))
    );
    assert_eq!(
        icon_svg_interactive_style(&theme, svg::Status::Hovered, true, false).color,
        Some(text)
    );
    assert_eq!(icon_svg_interactive_style(&theme, svg::Status::Idle, true, true).color, Some(text));
    assert_eq!(
        icon_svg_interactive_style(&theme, svg::Status::Hovered, false, true).color,
        Some(text.scale_alpha(0.35))
    );
}

#[test]
fn icon_button_builds_tooltip_wrapped_button() {
    let element = icon_button(Icon::Gear, "Settings", TooltipPosition::Bottom, Message::NewTab);

    assert_size(&element, Length::Shrink, Length::Fixed(24.0));
    assert_eq!(element.as_widget().children().len(), 2);
}

#[test]
fn icon_toggle_button_builds_active_tooltip_wrapped_button() {
    let element = icon_toggle_button(
        Icon::LayoutSidebar,
        "Toggle sidebar",
        TooltipPosition::Bottom,
        true,
        Message::NewTab,
    );

    assert_size(&element, Length::Shrink, Length::Fixed(24.0));
    assert_eq!(element.as_widget().children().len(), 2);
}

#[test]
fn icon_toggle_button_opt_without_message_still_renders_disabled_button() {
    let element = icon_toggle_button_opt(
        Icon::LayoutSidebarReverse,
        "Toggle panel",
        TooltipPosition::Bottom,
        false,
        None,
    );

    assert_size(&element, Length::Shrink, Length::Fixed(24.0));
    assert_eq!(element.as_widget().children().len(), 2);
}

#[test]
fn icon_toggle_button_style_covers_disabled_hovered_pressed_active_and_idle() {
    for (theme, hover_range, press_range) in
        [(Theme::Light, 0.06..=0.10, 0.06..=0.10), (Theme::Dark, 0.08..=0.12, 0.08..=0.12)]
    {
        let text = theme.palette().text;

        let disabled = icon_toggle_button_style(&theme, button::Status::Hovered, false, true);
        assert_eq!(disabled.background, None);
        assert_eq!(disabled.text_color, text.scale_alpha(0.35));

        let hovered = icon_toggle_button_style(&theme, button::Status::Hovered, true, false);
        let hovered_bg = background_color(hovered.background);
        assert!(hover_range.contains(&hovered_bg.a), "hovered alpha {hovered_bg:?}");
        assert_eq!(hovered.text_color, text);
        assert_eq!(hovered.border.width, 0.0);

        let active_hovered = icon_toggle_button_style(&theme, button::Status::Hovered, true, true);
        assert_eq!(active_hovered.background, hovered.background);

        let pressed = icon_toggle_button_style(&theme, button::Status::Pressed, true, false);
        let pressed_bg = background_color(pressed.background);
        assert!(press_range.contains(&pressed_bg.a), "pressed alpha {pressed_bg:?}");
        assert!(pressed_bg.a > hovered_bg.a);
        assert_eq!(pressed.text_color, text);

        let active = icon_toggle_button_style(&theme, button::Status::Active, true, true);
        let active_bg = background_color(active.background);
        assert!(active_bg.a > 0.0 && active_bg.a < hovered_bg.a);
        assert_eq!(active.text_color, text);

        let idle = icon_toggle_button_style(&theme, button::Status::Active, true, false);
        assert_eq!(idle.background, None);
        assert_eq!(idle.border.width, 0.0);
        assert_eq!(idle.border.color, Color::TRANSPARENT);
        assert_eq!(idle.text_color, text.scale_alpha(0.72));
    }
}

#[test]
fn icon_toggle_button_style_pressed_state_precedes_active_state() {
    let theme = Theme::Dark;

    let active = icon_toggle_button_style(&theme, button::Status::Active, true, true);
    let pressed = icon_toggle_button_style(&theme, button::Status::Pressed, true, true);

    assert!(background_color(pressed.background).a > background_color(active.background).a);
    assert_eq!(pressed.border.width, 0.0);
    assert_eq!(pressed.border.color, Color::TRANSPARENT);
}

#[test]
fn icon_tooltip_style_uses_elevated_glass_and_preserves_readable_text() {
    for theme in [Theme::Dark, Theme::Light] {
        let style = icon_tooltip_style(&theme);
        let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Balanced, false, false);

        assert_eq!(style.text_color, Some(theme.extended_palette().background.base.text));
        assert!(matches!(style.background, Some(Background::Gradient(_))));
        assert_eq!(style.border.width, 1.0);
        assert_eq!(style.border.color, tokens.hairline);
        assert!((0.06..=0.09).contains(&style.border.color.a));
        assert!(style.shadow.blur_radius >= 24.0);

        let glass_style = icon_tooltip_glass_style(&tokens);
        assert_eq!(glass_style.border.color, tokens.hairline);
    }
}

#[test]
fn menu_button_style_covers_active_hovered_pressed_and_idle_states() {
    for (theme, expected_range) in [(Theme::Light, 0.06..=0.10), (Theme::Dark, 0.08..=0.12)] {
        let text = theme.palette().text;

        let idle = menu_button_style(&theme, button::Status::Active, false);
        assert_eq!(idle.background, Some(Background::Color(Color::TRANSPARENT)));
        assert_eq!(idle.border.width, 0.0);
        assert_eq!(idle.border.color, Color::TRANSPARENT);
        assert_eq!(idle.text_color, text.scale_alpha(0.72));

        let active = menu_button_style(&theme, button::Status::Active, true);
        assert!(expected_range.contains(&background_color(active.background).a));
        assert_eq!(active.text_color, text);

        let hovered = menu_button_style(&theme, button::Status::Hovered, false);
        assert!(expected_range.contains(&background_color(hovered.background).a));
        assert_eq!(hovered.text_color, text);

        let pressed = menu_button_style(&theme, button::Status::Pressed, false);
        assert!(expected_range.contains(&background_color(pressed.background).a));
        assert!(background_color(pressed.background).a > background_color(hovered.background).a);
        assert_eq!(pressed.text_color, text);
    }
}

#[test]
fn workspace_mode_button_is_transparent_at_rest_and_uses_glass_pill_on_hover() {
    for theme in [Theme::Light, Theme::Dark] {
        let idle = workspace_mode_button_style(&theme, button::Status::Active, false);
        let hovered = workspace_mode_button_style(&theme, button::Status::Hovered, false);
        let open = workspace_mode_button_style(&theme, button::Status::Active, true);

        assert_eq!(idle.background, Some(Background::Color(Color::TRANSPARENT)));
        assert_eq!(idle.border.width, 0.0);
        assert_eq!(idle.border.radius.top_left, 7.0);
        assert!(background_color(hovered.background).a > 0.0);
        assert!(background_color(open.background).a > 0.0);
    }
}

#[test]
fn menu_container_uses_fixed_menu_width() {
    let content: Element<'_, Message> = text("content").into();
    let element = menu_container(content);

    assert_size(&element, Length::Fixed(220.0), Length::Shrink);
}

#[test]
fn menu_container_with_glass_uses_fixed_width_and_supports_specular_tokens() {
    let mut tokens =
        resolve_glass_tokens(&Theme::Dark, None, VisualQualityMode::Ultra, false, false);
    tokens.glass_style = GlassStyle::Obsidian;
    tokens.specular_top = Color::WHITE.scale_alpha(0.30);
    tokens.inner_highlight = Color::WHITE.scale_alpha(0.12);

    let style = menu_container_glass_style(&tokens);
    assert!(matches!(style.background, Some(Background::Gradient(_))));
    assert_eq!(style.border.width, 1.0);
    assert!(style.shadow.blur_radius >= 24.0);

    let content: Element<'_, Message> = text("content").into();
    let element = menu_container_with_glass(content, &tokens);
    assert_size(&element, Length::Fixed(220.0), Length::Shrink);
}

#[test]
fn menu_container_style_uses_elevated_glass_hairline_and_diffuse_shadow() {
    for theme in [Theme::Dark, Theme::Light] {
        let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Balanced, false, false);
        let style = menu_container_style(&theme);

        assert_eq!(style.text_color, Some(tokens.text_primary));
        assert!(matches!(style.background, Some(Background::Gradient(_))));
        assert_eq!(style.border.width, 1.0);
        assert_eq!(style.border.color, tokens.hairline);
        assert!((0.06..=0.09).contains(&style.border.color.a));
        assert_eq!(style.shadow, tokens.shadow_elevated);
    }
}

#[test]
fn menu_item_button_style_covers_disabled_hovered_and_idle_states() {
    let theme = Theme::Light;

    let disabled = menu_item_button_style(&theme, button::Status::Hovered, false);
    assert_eq!(disabled.background, None);
    assert_eq!(disabled.text_color, theme.palette().text.scale_alpha(0.35));

    let hovered = menu_item_button_style(&theme, button::Status::Hovered, true);
    let Some(Background::Color(fill)) = hovered.background else {
        panic!("hovered menu item must have a solid background");
    };
    assert_eq!(fill.a, 1.0);
    assert!(hovered.text_color.relative_contrast(fill) >= 4.5);
    assert_eq!(hovered.text_color, Color::WHITE);

    let idle = menu_item_button_style(&theme, button::Status::Active, true);
    assert_eq!(idle.background, None);
    assert_eq!(idle.text_color, theme.palette().text);
}

#[test]
fn menu_item_button_style_pressed_enabled_item_uses_idle_colors() {
    let theme = Theme::Dark;
    let style = menu_item_button_style(&theme, button::Status::Pressed, true);

    assert_eq!(style.background, None);
    assert_eq!(style.text_color, theme.palette().text);
}

#[test]
fn menu_separator_fills_width_and_shrinks_height() {
    let element = menu_separator();

    assert_size(&element, Length::Fill, Length::Shrink);
}

#[test]
fn menu_separator_style_uses_hairline_alpha_boundary() {
    for theme in [Theme::Dark, Theme::Light] {
        let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Balanced, false, false);
        let bg = background_color(menu_separator_style(&theme).background);

        assert_eq!(bg, tokens.hairline);
        assert!((0.06..=0.09).contains(&bg.a));
    }
}
