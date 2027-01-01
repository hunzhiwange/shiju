use super::*;
use crate::glass::{ActiveThemeSkin, GlassStyle, VisualQualityMode, resolve_glass_tokens};
use desktop_theme::ThemeChrome;

fn assert_color_close(actual: Color, expected: Color) {
    let epsilon = 0.001;
    assert!((actual.r - expected.r).abs() < epsilon, "red channel {actual:?} != {expected:?}");
    assert!((actual.g - expected.g).abs() < epsilon, "green channel {actual:?} != {expected:?}");
    assert!((actual.b - expected.b).abs() < epsilon, "blue channel {actual:?} != {expected:?}");
    assert!((actual.a - expected.a).abs() < epsilon, "alpha channel {actual:?} != {expected:?}");
}

fn style_background_color(style: iced::widget::container::Style) -> Color {
    match style.background.expect("style should define background") {
        Background::Color(color) => color,
        other => panic!("expected solid color background, got {other:?}"),
    }
}

fn style_gradient_endpoints(style: iced::widget::container::Style) -> (Color, Color) {
    match style.background.expect("style should define background") {
        Background::Gradient(Gradient::Linear(linear)) => {
            let stops: Vec<Color> = linear.stops.into_iter().flatten().map(|s| s.color).collect();
            assert!(stops.len() >= 2, "expected at least 2 gradient stops");
            (stops[0], *stops.last().unwrap())
        }
        other => panic!("expected linear gradient background, got {other:?}"),
    }
}

#[test]
fn toast_palette_maps_each_kind_to_expected_icon_colors_and_title() {
    let cases = [
        (
            ToastKind::Success,
            Icon::Check,
            Color::from_rgb8(0x28, 0x8F, 0x61),
            Color::from_rgb8(0xE8, 0xF7, 0xEF),
            "操作已完成",
        ),
        (
            ToastKind::Info,
            Icon::QuestionCircle,
            Color::from_rgb8(0x2A, 0x6F, 0xC2),
            Color::from_rgb8(0xE8, 0xF1, 0xFE),
            "提示",
        ),
        (
            ToastKind::Warning,
            Icon::QuestionCircle,
            Color::from_rgb8(0xB5, 0x7A, 0x00),
            Color::from_rgb8(0xFF, 0xF4, 0xD6),
            "请注意",
        ),
        (
            ToastKind::Error,
            Icon::X,
            Color::from_rgb8(0xC5, 0x3E, 0x3E),
            Color::from_rgb8(0xFE, 0xEA, 0xEA),
            "操作失败",
        ),
    ];

    for (kind, icon, accent, background, title) in cases {
        let palette = toast_palette(kind);
        assert_eq!(palette.icon, icon);
        assert_color_close(palette.accent, accent);
        assert_color_close(palette.background, background);
        assert_eq!(palette.title, title);
    }
}

#[test]
fn theme_detection_distinguishes_dark_and_light_palettes() {
    assert!(is_dark_theme(&Theme::Dark));
    assert!(!is_dark_theme(&Theme::Light));
}

#[test]
fn icon_svg_constructs_static_svg_with_requested_icon() {
    let svg = icon_svg(Icon::Check, 14.0, Color::from_rgb8(0x28, 0x8F, 0x61));

    std::hint::black_box(svg);
}

#[test]
fn toast_badge_style_adjusts_alpha_for_theme() {
    let accent = Color::from_rgb8(0x2A, 0x6F, 0xC2);

    let light = toast_icon_badge_style(&Theme::Light, accent);
    assert_color_close(style_background_color(light), accent.scale_alpha(0.12));

    let dark = toast_icon_badge_style(&Theme::Dark, accent);
    assert_color_close(style_background_color(dark), accent.scale_alpha(0.18));
    assert_color_close(dark.border.color, accent.scale_alpha(0.36));
    assert_eq!(dark.border.width, 1.0);
}

#[test]
fn toast_badge_style_preserves_circular_border_geometry_across_themes() {
    let accent = Color::from_rgb8(0x2A, 0x6F, 0xC2);

    for theme in [Theme::Light, Theme::Dark] {
        let style = toast_icon_badge_style(&theme, accent);

        assert_eq!(style.border.width, 1.0);
        assert_eq!(style.border.radius.top_left, 999.0);
        assert_eq!(style.border.radius.top_right, 999.0);
        assert_eq!(style.border.radius.bottom_right, 999.0);
        assert_eq!(style.border.radius.bottom_left, 999.0);
    }
}

#[test]
fn toast_message_text_color_uses_theme_specific_alpha() {
    assert_color_close(
        toast_message_text_color(&Theme::Light),
        Theme::Light.palette().text.scale_alpha(0.88),
    );
    assert_color_close(
        toast_message_text_color(&Theme::Dark),
        Theme::Dark.extended_palette().background.base.text.scale_alpha(0.94),
    );
}

#[test]
fn toast_card_style_uses_theme_specific_background_border_and_shadow() {
    let palette = toast_palette(ToastKind::Warning);

    let light = toast_card_style(&Theme::Light, palette.accent, palette.background);
    let (light_top, light_bottom) = style_gradient_endpoints(light);
    assert!(light_top.a > 0.90 && light_bottom.a > 0.90);
    assert!(light_top.r >= light_bottom.r);
    assert_color_close(light.border.color, palette.accent.scale_alpha(0.22));
    assert_color_close(light.shadow.color, Color::from_rgb8(15, 23, 42).scale_alpha(0.10));
    assert_eq!(light.shadow.offset.x, 0.0);
    assert_eq!(light.shadow.offset.y, 14.0);
    assert_eq!(light.shadow.blur_radius, 26.0);

    let dark = toast_card_style(&Theme::Dark, palette.accent, palette.background);
    let (dark_top, dark_bottom) = style_gradient_endpoints(dark);
    assert!(dark_top.a >= 0.90 && dark_bottom.a >= 0.90);
    assert_ne!(dark_bottom, Theme::Dark.extended_palette().background.base.color);
    assert_color_close(dark.border.color, palette.accent.scale_alpha(0.38));
    assert_color_close(dark.shadow.color, Color::BLACK.scale_alpha(0.34));
}

#[test]
fn toast_card_glass_style_and_view_with_glass_follow_resolved_tokens() {
    let skin = ActiveThemeSkin {
        theme_id: "obsidian-glass".to_string(),
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Obsidian),
            specular_intensity: Some(74),
            hairline_alpha: Some(9),
            ..ThemeChrome::default()
        },
        ..ActiveThemeSkin::default()
    };
    let dark_tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&skin), VisualQualityMode::Ultra, false, true);
    let light_tokens =
        resolve_glass_tokens(&Theme::Light, None, VisualQualityMode::Balanced, false, false);

    let dark_card = toast_card_glass_style(&dark_tokens, ToastKind::Error);
    let light_card = toast_card_glass_style(&light_tokens, ToastKind::Success);

    assert_eq!(dark_card.border.width, 1.0);
    assert_eq!(dark_card.shadow, dark_tokens.shadow_elevated);
    assert_eq!(light_card.shadow, light_tokens.shadow_elevated);
    assert_ne!(dark_card.border.color, light_card.border.color);

    let sample = Toast {
        id: 1,
        kind: ToastKind::Info,
        message: "已同步主题".to_string(),
        localized_message: None,
    };
    let rendered =
        view_with_glass(Some(&sample), DesktopLocale::SimplifiedChinese, Some(()), &dark_tokens);
    assert_eq!(rendered.as_widget().children().len(), 2);

    let summary = Toast {
        id: 2,
        kind: ToastKind::Summary { success: true },
        message: "完成".to_string(),
        localized_message: None,
    };
    let rendered_summary: Element<'_, ()> =
        view_with_glass(Some(&summary), DesktopLocale::SimplifiedChinese, None, &dark_tokens);
    assert_eq!(rendered_summary.as_widget().children().len(), 2);

    let empty: Element<'_, ()> =
        view_with_glass(None, DesktopLocale::SimplifiedChinese, None, &dark_tokens);
    assert_eq!(empty.as_widget().size().width, Length::Fixed(0.0));
}

#[test]
fn toast_card_style_preserves_border_and_shadow_geometry_across_themes() {
    let palette = toast_palette(ToastKind::Info);

    for theme in [Theme::Light, Theme::Dark] {
        let style = toast_card_style(&theme, palette.accent, palette.background);

        assert_eq!(style.border.width, 1.0);
        assert_eq!(style.border.radius.top_left, 12.0);
        assert_eq!(style.border.radius.top_right, 12.0);
        assert_eq!(style.border.radius.bottom_right, 12.0);
        assert_eq!(style.border.radius.bottom_left, 12.0);
        assert_eq!(style.shadow.offset.x, 0.0);
        assert_eq!(style.shadow.offset.y, 14.0);
        assert_eq!(style.shadow.blur_radius, 26.0);
    }
}

#[test]
fn confirm_dialog_constructs_overlay_with_actions() {
    std::hint::black_box(confirm_dialog("删除项目", "该操作不可撤销", "删除", "取消", (), ()));
}
