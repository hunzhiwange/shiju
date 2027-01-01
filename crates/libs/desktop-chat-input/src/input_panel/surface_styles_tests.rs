use super::composer::{
    ComposerAppearance, composer_has_ambient_glow, composer_surface_with_appearance,
};
use super::model_popover::{
    MODEL_POPOVER_GUTTER_PX, MODEL_POPOVER_SCROLLBAR_WIDTH, model_option_button_style,
    model_popover_glass_style, model_popover_style,
};
use super::surface_styles::*;
use desktop_theme::{ActiveThemeSkin, ChromeStyleOverrides, ThemeChrome};
use desktop_ui_controls::glass::{
    AmbientGlowStyle, GlassStyle, VisualQualityMode, resolve_glass_tokens,
};
use iced::widget::{Space, button, image, text_editor};
use iced::{Background, Color, Degrees, Gradient, Radians, Theme};

fn background_color(background: &Option<Background>) -> Color {
    match background {
        Some(Background::Color(color)) => *color,
        other => panic!("expected color background, got {other:?}"),
    }
}

fn gradient_stops(background: &Option<Background>) -> (Radians, Vec<(f32, Color)>) {
    match background {
        Some(Background::Gradient(Gradient::Linear(linear))) => {
            let stops =
                linear.stops.into_iter().flatten().map(|stop| (stop.offset, stop.color)).collect();
            (linear.angle, stops)
        }
        other => panic!("expected linear gradient background, got {other:?}"),
    }
}

fn obsidian_skin(ambient_glow: AmbientGlowStyle) -> ActiveThemeSkin {
    ActiveThemeSkin {
        theme_id: "obsidian-glass".to_string(),
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Obsidian),
            blur_radius_px: Some(24),
            specular_intensity: Some(76),
            hairline_alpha: Some(9),
            ambient_glow: Some(ambient_glow),
            ..ThemeChrome::default()
        },
        ..ActiveThemeSkin::default()
    }
}

fn porcelain_skin(ambient_glow: AmbientGlowStyle) -> ActiveThemeSkin {
    ActiveThemeSkin {
        theme_id: "porcelain-glass".to_string(),
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Frosted),
            blur_radius_px: Some(22),
            specular_intensity: Some(70),
            hairline_alpha: Some(8),
            ambient_glow: Some(ambient_glow),
            ..ThemeChrome::default()
        },
        ..ActiveThemeSkin::default()
    }
}

fn assert_color(actual: Color, expected: Color) {
    const EPSILON: f32 = 1.0e-6;
    assert!(
        (actual.r - expected.r).abs() < EPSILON
            && (actual.g - expected.g).abs() < EPSILON
            && (actual.b - expected.b).abs() < EPSILON
            && (actual.a - expected.a).abs() < EPSILON,
        "expected {expected:?}, got {actual:?}"
    );
}

#[test]
fn bottom_bar_constants_keep_compact_control_dimensions() {
    assert_eq!(BOTTOM_BAR_ICON_BUTTON_SIZE, 34.0);
    assert_eq!(BOTTOM_BAR_ICON_SIZE, 17.0);
    assert_eq!(BOTTOM_BAR_LARGE_ICON_SIZE, 14.0);
    assert_eq!(BOTTOM_BAR_CHEVRON_ICON_SIZE, 11.0);
    assert_eq!(BOTTOM_BAR_LABEL_SIZE, 12.0);
}

#[test]
fn quick_message_button_style_keeps_light_and_dark_actions_distinguishable() {
    for theme in [Theme::Light, Theme::Dark] {
        let message = quick_message_button_style(&theme, button::Status::Active, false);
        let action = quick_message_button_style(&theme, button::Status::Active, true);

        assert_ne!(message.background, action.background);
        assert_eq!(message.border.radius.top_left, 9.0);
        assert_eq!(action.border.width, 0.0);
    }
}

#[test]
fn quick_message_group_menu_and_action_badge_support_dark_theme() {
    for theme in [Theme::Light, Theme::Dark] {
        let inactive = quick_message_group_button_style(&theme, button::Status::Active, false);
        let active = quick_message_group_button_style(&theme, button::Status::Active, true);
        assert_ne!(inactive.background, active.background);

        let menu = quick_message_menu_style(&theme);
        assert_eq!(background_color(&menu.background).a, 1.0);
        assert_eq!(menu.border.width, 1.0);

        let badge = quick_message_action_badge_style(&theme);
        assert!(badge.background.is_some());
        assert!(badge.text_color.is_some());
    }
}

#[test]
fn shiju_menu_styles_support_light_and_dark_themes() {
    for theme in [Theme::Light, Theme::Dark] {
        let idle = shiju_skill_button_style(&theme, button::Status::Active, false);
        let selected = shiju_skill_button_style(&theme, button::Status::Active, true);
        let hovered = shiju_skill_button_style(&theme, button::Status::Hovered, false);

        assert_ne!(idle.background, selected.background);
        assert_ne!(idle.background, hovered.background);
        assert_eq!(selected.border.width, 0.0);
        assert!(selected.text_color.a >= 0.88);

        let menu = quick_message_menu_style(&theme);
        assert!(menu.background.is_some());
        assert_eq!(menu.border.width, 1.0);

        let upgrade = shiju_upgrade_button_style(&theme, button::Status::Active, true);
        let upgrade_hovered = shiju_upgrade_button_style(&theme, button::Status::Hovered, true);
        let upgrade_disabled = shiju_upgrade_button_style(&theme, button::Status::Disabled, false);
        assert!(upgrade.background.is_some());
        assert_ne!(upgrade.background, upgrade_hovered.background);
        assert_eq!(upgrade.border.width, 1.0);
        assert!(upgrade.text_color.a >= 0.94);
        assert!(upgrade_disabled.background.is_none());
        assert_eq!(upgrade_disabled.border.width, 0.0);
        assert!(upgrade_disabled.text_color.a <= 0.42);
    }
}

#[test]
fn tooltip_dark_style_is_theme_independent() {
    for theme in [Theme::Light, Theme::Dark] {
        let style = tooltip_dark_style(&theme);

        assert_color(background_color(&style.background), Color::from_rgba8(12, 13, 15, 0.97));
        assert_eq!(style.text_color, Some(Color::WHITE));
        assert_eq!(style.border.width, 1.0);
        assert_color(style.border.color, Color::from_rgba8(255, 255, 255, 0.08));
        assert_color(style.shadow.color, Color::BLACK.scale_alpha(0.32));
        assert_eq!(style.shadow.offset, iced::Vector::new(0.0, 6.0));
        assert_eq!(style.shadow.blur_radius, 20.0);
    }
}

#[test]
fn square_icon_button_style_maps_theme_status_and_enabled_state() {
    for (theme, is_dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        let text = theme.palette().text;
        for (status, background) in [
            (button::Status::Active, None),
            (button::Status::Hovered, Some(text.scale_alpha(0.09).into())),
            (button::Status::Pressed, Some(text.scale_alpha(0.14).into())),
            (button::Status::Disabled, None),
        ] {
            let style = square_icon_button_style(&theme, status, true);
            assert_eq!(style.background, background);
            assert_eq!(style.border.width, 0.0);
            assert_color(style.text_color, selector_text_color(&theme, false));
        }

        let disabled = square_icon_button_style(&theme, button::Status::Active, false);
        assert_color(disabled.text_color, text.scale_alpha(if is_dark { 0.36 } else { 0.42 }));
    }
}

#[test]
fn round_icon_button_style_is_transparent_at_rest_and_reveals_glass_on_hover() {
    for (theme, is_dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        let hover_bg = if is_dark {
            Color::WHITE.scale_alpha(0.085)
        } else {
            Color::from_rgba8(15, 23, 42, 0.065)
        };
        let pressed_bg = if is_dark {
            Color::WHITE.scale_alpha(0.14)
        } else {
            Color::from_rgba8(15, 23, 42, 0.11)
        };

        for status in [button::Status::Active, button::Status::Disabled] {
            let style = round_icon_button_style(&theme, status, true);
            assert!(style.background.is_none(), "idle round icon button should be transparent");
            assert_eq!(style.border.width, 0.0);
            assert_eq!(style.border.color, Color::TRANSPARENT);
            assert_eq!(style.shadow.blur_radius, 0.0);
        }

        for (status, expected_bg) in
            [(button::Status::Hovered, hover_bg), (button::Status::Pressed, pressed_bg)]
        {
            let style = round_icon_button_style(&theme, status, true);
            assert_color(background_color(&style.background), expected_bg);
            assert_eq!(style.border.width, 0.0);
            assert_eq!(style.border.color, Color::TRANSPARENT);
            assert_eq!(style.shadow.blur_radius, 0.0);
        }

        let enabled = round_icon_button_style(&theme, button::Status::Active, true);
        let disabled = round_icon_button_style(&theme, button::Status::Active, false);
        assert_color(
            enabled.text_color,
            theme.palette().text.scale_alpha(if is_dark { 0.88 } else { 0.84 }),
        );
        assert_color(
            disabled.text_color,
            theme.palette().text.scale_alpha(if is_dark { 0.36 } else { 0.42 }),
        );
    }
}

#[test]
fn selector_typography_and_colors_map_theme_and_highlight_state() {
    assert_eq!(selector_label_font().weight, iced::font::Weight::Medium);

    for (theme, is_dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        assert_color(
            selector_text_color(&theme, true),
            theme.palette().text.scale_alpha(if is_dark { 0.97 } else { 0.95 }),
        );
        assert_color(
            selector_text_color(&theme, false),
            theme.palette().text.scale_alpha(if is_dark { 0.92 } else { 0.88 }),
        );
        assert_color(
            selector_chevron_color(&theme, true),
            theme.palette().text.scale_alpha(if is_dark { 0.72 } else { 0.68 }),
        );
        assert_color(
            selector_chevron_color(&theme, false),
            theme.palette().text.scale_alpha(if is_dark { 0.58 } else { 0.62 }),
        );
    }
}

#[test]
fn selector_pill_button_style_covers_all_surface_branches() {
    for (theme, is_dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        let palette = theme.palette();
        for highlighted in [false, true] {
            let idle = highlighted.then(|| {
                Background::Color(palette.primary.scale_alpha(if is_dark { 0.14 } else { 0.10 }))
            });
            let hovered = Some(Background::Color(if highlighted {
                palette.primary.scale_alpha(if is_dark { 0.19 } else { 0.14 })
            } else if is_dark {
                Color::WHITE.scale_alpha(0.08)
            } else {
                Color::from_rgba8(15, 23, 42, 0.06)
            }));
            let pressed = Some(Background::Color(if highlighted {
                palette.primary.scale_alpha(if is_dark { 0.24 } else { 0.18 })
            } else if is_dark {
                Color::WHITE.scale_alpha(0.13)
            } else {
                Color::from_rgba8(15, 23, 42, 0.10)
            }));

            for (status, background) in [
                (button::Status::Active, idle),
                (button::Status::Hovered, hovered),
                (button::Status::Pressed, pressed),
                (button::Status::Disabled, idle),
            ] {
                let style = selector_pill_button_style(&theme, status, highlighted);
                assert_eq!(style.background, background);
                assert_eq!(style.border.width, if highlighted { 1.0 } else { 0.0 });
                assert_eq!(style.shadow, iced::Shadow::default());
                assert_color(style.text_color, selector_text_color(&theme, highlighted));
            }
        }

        // Unhighlighted composer selector stays transparent and borderless at rest.
        let unhighlighted = composer_selector_button_style(&theme, button::Status::Active, false);
        assert!(unhighlighted.background.is_none());
        assert_eq!(unhighlighted.border.width, 0.0);
    }
}

#[test]
fn selectable_list_button_style_covers_selection_and_pointer_states() {
    for (theme, is_dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        let primary = theme.palette().primary;
        let neutral_hover = theme.palette().text.scale_alpha(if is_dark { 0.08 } else { 0.06 });

        let idle = selectable_list_button_style(&theme, button::Status::Active, false);
        assert!(idle.background.is_none());
        assert_eq!(idle.border.width, 0.0);
        assert_color(
            idle.text_color,
            theme.palette().text.scale_alpha(if is_dark { 0.90 } else { 0.88 }),
        );

        let disabled = selectable_list_button_style(&theme, button::Status::Disabled, false);
        assert!(disabled.background.is_none());
        assert_eq!(disabled.border.width, 0.0);

        for status in [button::Status::Hovered, button::Status::Pressed] {
            let style = selectable_list_button_style(&theme, status, false);
            assert_color(background_color(&style.background), neutral_hover);
            assert_eq!(style.border.width, 0.0);
        }

        let selected = selectable_list_button_style(&theme, button::Status::Active, true);
        assert_color(
            background_color(&selected.background),
            primary.scale_alpha(if is_dark { 0.15 } else { 0.10 }),
        );
        assert_color(selected.text_color, selector_text_color(&theme, true));

        for status in [button::Status::Hovered, button::Status::Pressed] {
            let style = selectable_list_button_style(&theme, status, true);
            assert_color(
                background_color(&style.background),
                primary.scale_alpha(if is_dark { 0.19 } else { 0.13 }),
            );
            assert_eq!(style.border.width, 0.0);
        }
    }
}

#[test]
fn popover_style_uses_elevated_glass_surface_with_hairline_and_soft_shadow() {
    let expected_angle: Radians = Degrees(180.0).into();
    for (theme, is_dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        let style = popover_style(&theme);
        let (angle, stops) = gradient_stops(&style.background);
        assert!((angle.0 - expected_angle.0).abs() < 1e-4);
        assert_eq!(stops.len(), 2);
        assert!(stops[0].1.r >= stops[1].1.r);
        assert_eq!(style.border.width, 1.0);
        assert!(
            style.border.color.a <= 0.30,
            "popover should use hairline border instead of opaque heavy stroke: {:?}",
            style.border.color
        );
        assert_eq!(style.border.radius, 18.0.into());
        assert!(style.shadow.blur_radius >= 24.0);
        assert!(style.shadow.offset.y >= 10.0);
        assert_eq!(style.shadow.color.a > 0.25, is_dark);

        let model_style = model_popover_style(&theme);
        assert_eq!(model_style.border, style.border);
        assert_eq!(model_style.shadow, style.shadow);
    }

    assert_eq!(MODEL_POPOVER_SCROLLBAR_WIDTH, 4.0);
    assert_eq!(MODEL_POPOVER_GUTTER_PX, 7.0);

    let disabled_option =
        model_option_button_style(&Theme::Dark, button::Status::Active, false, false);
    assert!(disabled_option.background.is_none());
    assert!((disabled_option.text_color.a - 0.55).abs() < 1e-5);
}

#[test]
fn input_card_style_blends_primary_color_only_during_drop_hover() {
    let expected_angle: Radians = Degrees(180.0).into();
    for (theme, is_dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        let base = desktop_theme::theme_catalog::input_surface_color(
            &theme,
            if is_dark { 0.94 } else { 0.96 },
        );
        let normal_border = if is_dark {
            Color::WHITE.scale_alpha(0.11)
        } else {
            Color::from_rgba8(15, 23, 42, 0.09)
        };
        let primary = theme.palette().primary;
        let blended = Color::from_rgba(
            base.r * 0.94 + primary.r * 0.06,
            base.g * 0.94 + primary.g * 0.06,
            base.b * 0.94 + primary.b * 0.06,
            base.a,
        );

        let normal = input_card_style(&theme, false, None);
        let (normal_angle, normal_stops) = gradient_stops(&normal.background);
        assert!((normal_angle.0 - expected_angle.0).abs() < 1e-4);
        assert_eq!(normal_stops.len(), 2);
        assert_color(normal_stops[1].1, base);
        assert!(normal_stops[0].1.r >= normal_stops[1].1.r);
        assert_color(normal.border.color, normal_border);
        assert!(normal.border.color.a <= 0.15, "dark 0.72 heavy border must be removed");

        let hovered = input_card_style(&theme, true, None);
        let (_hovered_angle, hovered_stops) = gradient_stops(&hovered.background);
        assert_color(hovered_stops[1].1, blended);
        assert_color(hovered.border.color, primary.scale_alpha(0.84));
        assert!(hovered.shadow.blur_radius > normal.shadow.blur_radius);

        for style in [normal, hovered] {
            assert_eq!(style.border.width, 1.0);
            assert!(style.shadow.blur_radius >= 14.0);
        }
    }
}

#[test]
fn input_surface_shadow_is_subtle_and_skin_overrides_survive() {
    for (theme, max_shadow_alpha) in [(Theme::Light, 0.08), (Theme::Dark, 0.22)] {
        let style = input_card_style(&theme, false, None);
        assert!(style.shadow.color.a <= max_shadow_alpha);
        assert!(style.shadow.offset.y <= 6.0);
        assert!(style.shadow.blur_radius <= 18.0);
        assert_eq!(style.border.radius, 16.0.into());
    }

    let chrome = desktop_theme::theme_catalog::ChromeStyleOverrides {
        input_bg: Some(Color::from_rgb8(0x11, 0x22, 0x33)),
        input_border: Some(Color::from_rgb8(0x44, 0x55, 0x66)),
        radius_px: Some(11.0),
        ..Default::default()
    };
    let skinned = input_card_style(&Theme::Dark, false, Some(&chrome));
    let (_, skinned_stops) = gradient_stops(&skinned.background);
    assert_color(skinned_stops[1].1, Color::from_rgb8(0x11, 0x22, 0x33));
    assert_color(skinned.border.color, Color::from_rgb8(0x44, 0x55, 0x66));
    assert_eq!(skinned.border.radius, 11.0.into());

    let hovered = input_card_style(&Theme::Dark, true, Some(&chrome));
    assert_color(hovered.border.color, Theme::Dark.palette().primary.scale_alpha(0.84));
    assert_ne!(hovered.background, skinned.background);
}

#[test]
fn manual_context_card_style_tints_surface_by_theme() {
    for (theme, is_dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        let primary = theme.palette().primary;
        let expected_background = if is_dark {
            Color::from_rgba(
                primary.r * 0.20 + 18.0 / 255.0 * 0.80,
                primary.g * 0.20 + 19.0 / 255.0 * 0.80,
                primary.b * 0.20 + 22.0 / 255.0 * 0.80,
                0.96,
            )
        } else {
            Color::from_rgba(
                primary.r * 0.08 + 250.0 / 255.0 * 0.92,
                primary.g * 0.08 + 251.0 / 255.0 * 0.92,
                primary.b * 0.08 + 253.0 / 255.0 * 0.92,
                1.0,
            )
        };
        for chrome in [
            ChromeStyleOverrides::default(),
            ChromeStyleOverrides { radius_px: Some(30.0), ..Default::default() },
        ] {
            let style = manual_context_card_style(&theme, composer_inner_radius(&chrome));
            let body = composer_body_style(&theme, false, &chrome);
            let composer = chat_composer_style(&theme, false, &chrome);
            assert_color(background_color(&style.background), expected_background);
            assert_eq!(style.border.width, 0.0);
            assert_eq!(style.border.radius, body.border.radius);
            assert_eq!(
                style.border.radius.top_left,
                composer.border.radius.top_left - COMPOSER_RIM
            );
        }
    }
}

#[test]
fn manual_context_card_button_style_highlights_only_pointer_states() {
    for (theme, is_dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        for status in [button::Status::Active, button::Status::Disabled] {
            let style = manual_context_card_button_style(&theme, status, 21.0);
            assert_color(background_color(&style.background), Color::TRANSPARENT);
            assert_eq!(style.border.width, 0.0);
            assert_eq!(style.border.color, Color::TRANSPARENT);
            assert_color(style.text_color, selector_text_color(&theme, true));
        }

        for status in [button::Status::Hovered, button::Status::Pressed] {
            let style = manual_context_card_button_style(&theme, status, 21.0);
            assert_color(
                background_color(&style.background),
                theme.palette().primary.scale_alpha(if is_dark { 0.10 } else { 0.06 }),
            );
        }
    }
}

#[test]
fn editor_style_maps_requesting_and_theme_colors() {
    for (theme, is_dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        let idle = editor_style(&theme, text_editor::Status::Active, false, None);
        assert_eq!(idle.background, Background::Color(Color::TRANSPARENT));
        assert_eq!(idle.border.width, 0.0);
        assert_color(
            idle.value,
            theme.palette().text.scale_alpha(if is_dark { 0.96 } else { 0.94 }),
        );
        assert_color(
            idle.selection,
            theme.palette().primary.scale_alpha(if is_dark { 0.26 } else { 0.18 }),
        );
        let expected_placeholder = if is_dark {
            theme.palette().text.scale_alpha(0.48)
        } else {
            theme.extended_palette().secondary.base.text.scale_alpha(0.56)
        };
        assert_color(idle.placeholder, expected_placeholder);

        let requesting =
            editor_style(&theme, text_editor::Status::Focused { is_hovered: true }, true, None);
        assert_color(requesting.value, theme.palette().text.scale_alpha(0.92));
        assert_color(requesting.selection, idle.selection);
        assert_color(requesting.placeholder, idle.placeholder);
    }
}

#[test]
fn input_panel_style_falls_back_without_active_chrome() {
    for theme in [Theme::Light, Theme::Dark] {
        let with_none = input_card_style(&theme, false, None);
        let with_empty = input_card_style(
            &theme,
            false,
            Some(&desktop_theme::theme_catalog::ChromeStyleOverrides::default()),
        );
        let (_, none_stops) = gradient_stops(&with_none.background);
        let (_, empty_stops) = gradient_stops(&with_empty.background);
        assert_color(none_stops[0].1, empty_stops[0].1);
        assert_color(none_stops[1].1, empty_stops[1].1);
        assert_color(with_none.border.color, with_empty.border.color);
        assert_eq!(with_none.border.radius, with_empty.border.radius);

        let editor_none = chat_editor_style(&theme, false, None);
        let editor_empty = chat_editor_style(
            &theme,
            false,
            Some(&desktop_theme::theme_catalog::ChromeStyleOverrides::default()),
        );
        assert_color(editor_none.value, editor_empty.value);
        assert_color(editor_none.placeholder, theme.palette().text.scale_alpha(0.60));
        assert_eq!(editor_none.border.width, 0.0);
        assert_eq!(editor_none.background, Background::Color(Color::TRANSPARENT));
    }
}

#[test]
fn input_card_style_applies_chrome_input_background() {
    let theme = Theme::Dark;
    let chrome = desktop_theme::theme_catalog::resolve_chrome_style(
        &desktop_theme::theme_catalog::ThemeChrome {
            input_bg: Some("#112233".to_string()),
            input_border: Some("#445566".to_string()),
            radius_px: Some(12),
            panel_alpha: Some(255),
            ..desktop_theme::theme_catalog::ThemeChrome::default()
        },
        &theme.palette(),
    );
    let style = input_card_style(&theme, false, Some(&chrome));
    let (_, stops) = gradient_stops(&style.background);
    assert_color(stops[1].1, Color::from_rgb8(0x11, 0x22, 0x33));
    assert_color(style.border.color, Color::from_rgb8(0x44, 0x55, 0x66));
    assert_eq!(style.border.radius, 12.0.into());
}

#[test]
fn input_card_style_more_transparent_with_wallpaper_chrome() {
    use std::path::PathBuf;

    use desktop_theme::theme_catalog::resolve_chrome_style_from_skin;

    let theme = Theme::Dark;
    let baseline = input_card_style(&theme, false, None);
    let (_, baseline_stops) = gradient_stops(&baseline.background);
    let baseline_alpha = baseline_stops[1].1.a;
    assert!(baseline_alpha > 0.9, "baseline input card should stay near-opaque");

    let with_wallpaper = ActiveThemeSkin {
        theme_id: "wallpaper-theme".to_string(),
        background_path: Some(PathBuf::from("/tmp/vibe-window-wallpaper.png")),
        cover_path: None,
        chat_header_path: None,
        chat_body_path: None,
        chat_input_path: None,
        chrome: ThemeChrome::default(),
        ..ActiveThemeSkin::default()
    };
    let chrome = resolve_chrome_style_from_skin(Some(&with_wallpaper), &theme);
    let wallpaper_style = input_card_style(&theme, false, Some(&chrome));
    let (_, wallpaper_stops) = gradient_stops(&wallpaper_style.background);
    let wallpaper_alpha = wallpaper_stops[1].1.a;
    assert!(
        wallpaper_alpha < 1.0 && wallpaper_alpha < baseline_alpha,
        "wallpaper chrome should make input card more transparent: baseline={baseline_alpha}, wallpaper={wallpaper_alpha}"
    );

    let no_wallpaper = ActiveThemeSkin {
        theme_id: "plain-theme".to_string(),
        background_path: None,
        cover_path: None,
        chat_header_path: None,
        chat_body_path: None,
        chat_input_path: None,
        chrome: ThemeChrome::default(),
        ..ActiveThemeSkin::default()
    };
    let plain_chrome = resolve_chrome_style_from_skin(Some(&no_wallpaper), &theme);
    let plain_style = input_card_style(&theme, false, Some(&plain_chrome));
    let (_, plain_stops) = gradient_stops(&plain_style.background);
    assert_color(plain_stops[1].1, baseline_stops[1].1);

    let explicit = ActiveThemeSkin {
        theme_id: "wallpaper-theme".to_string(),
        background_path: Some(PathBuf::from("/tmp/vibe-window-wallpaper.png")),
        cover_path: None,
        chat_header_path: None,
        chat_body_path: None,
        chat_input_path: None,
        chrome: ThemeChrome { panel_alpha: Some(90), ..ThemeChrome::default() },
        ..ActiveThemeSkin::default()
    };
    let explicit_chrome = resolve_chrome_style_from_skin(Some(&explicit), &theme);
    let explicit_style = input_card_style(&theme, false, Some(&explicit_chrome));
    let (_, explicit_stops) = gradient_stops(&explicit_style.background);
    assert!(
        (explicit_stops[1].1.a - 90.0 / 255.0).abs() < 1.0e-5,
        "explicit panel_alpha should win"
    );
}

#[test]
fn composer_glass_style_covers_obsidian_porcelain_and_reduced_transparency() {
    let expected_angle: Radians = Degrees(180.0).into();

    let obsidian = obsidian_skin(AmbientGlowStyle::FrostStardust);
    let obsidian_tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&obsidian), VisualQualityMode::Ultra, false, true);
    let porcelain = porcelain_skin(AmbientGlowStyle::Subtle);
    let porcelain_tokens = resolve_glass_tokens(
        &Theme::Light,
        Some(&porcelain),
        VisualQualityMode::Ultra,
        false,
        true,
    );
    let reduced_tokens = resolve_glass_tokens(
        &Theme::Dark,
        Some(&obsidian),
        VisualQualityMode::ReducedTransparency,
        true,
        true,
    );

    let obsidian_style = composer_glass_style(&obsidian_tokens, false, None);
    let porcelain_style = composer_glass_style(&porcelain_tokens, false, None);
    let reduced_style = composer_glass_style(&reduced_tokens, false, None);

    for (label, style, tokens) in [
        ("obsidian", obsidian_style, &obsidian_tokens),
        ("porcelain", porcelain_style, &porcelain_tokens),
        ("reduced", reduced_style, &reduced_tokens),
    ] {
        let (angle, stops) = gradient_stops(&style.background);
        assert!((angle.0 - expected_angle.0).abs() < 1e-4, "{label}");
        assert_eq!(stops.len(), 2, "{label}");
        assert!(
            stops[0].1.r >= stops[1].1.r,
            "{label} top stop should be at least as lit as bottom"
        );
        assert_eq!(style.border.width, 1.0, "{label}");
        assert_eq!(style.border.radius, tokens.radius_composer.into(), "{label}");
        assert!(style.shadow.blur_radius > tokens.shadow_card.blur_radius, "{label}");
        assert!(style.shadow.offset.y > tokens.shadow_card.offset.y, "{label}");

        let context = composer_context_glass_style(tokens, tokens.radius_composer);
        assert!(context.background.is_some(), "{label} context background");
        assert_eq!(context.border.width, 0.0, "{label} context border");

        let popover = popover_glass_style(tokens);
        let (_, pop_stops) = gradient_stops(&popover.background);
        assert_eq!(pop_stops.len(), 2, "{label} popover gradient");
        assert_eq!(popover.border.width, 1.0, "{label} popover hairline");
        assert_eq!(popover.shadow, tokens.shadow_elevated, "{label} popover shadow");
        assert_eq!(model_popover_glass_style(tokens), popover, "{label} model popover matches");
    }

    let (_, obsidian_stops) = gradient_stops(&obsidian_style.background);
    let (_, porcelain_stops) = gradient_stops(&porcelain_style.background);
    let (_, reduced_stops) = gradient_stops(&reduced_style.background);
    assert!(obsidian_stops[0].1.r < 0.30, "obsidian composer stays dark");
    assert!(porcelain_stops[0].1.r > 0.90, "porcelain composer stays bright");
    assert!(reduced_stops[0].1.a >= 0.96, "reduced transparency stays opaque");
    assert!(reduced_stops[1].1.a >= 0.96, "reduced transparency stays opaque");
    assert!(
        reduced_style.shadow.blur_radius < obsidian_style.shadow.blur_radius,
        "reduced transparency shrinks shadow blur"
    );
}

#[test]
fn composer_ambient_glow_layer_is_skipped_when_none_or_reduced_transparency() {
    let glow_skin = obsidian_skin(AmbientGlowStyle::FrostStardust);
    let glow_tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&glow_skin), VisualQualityMode::Ultra, false, true);
    let none_skin = obsidian_skin(AmbientGlowStyle::None);
    let none_tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&none_skin), VisualQualityMode::Ultra, false, true);
    let reduced_tokens = resolve_glass_tokens(
        &Theme::Dark,
        Some(&glow_skin),
        VisualQualityMode::ReducedTransparency,
        false,
        true,
    );

    assert!(composer_has_ambient_glow(&glow_tokens));
    assert!(!composer_has_ambient_glow(&none_tokens));
    assert!(!composer_has_ambient_glow(&reduced_tokens));

    let dummy_rim = image::Handle::from_rgba(1, 1, vec![255u8, 255, 255, 255]);
    let with_glow: iced::Element<'_, ()> = composer_surface_with_appearance(
        Space::new(),
        None,
        ComposerAppearance {
            glass: Some(glow_tokens),
            rim_texture: Some(dummy_rim.clone()),
            ambient_phase: 0.25,
            ..ComposerAppearance::default()
        },
    )
    .into();
    // Outer container forwards Stack[ambient_glow_layer, glass_shell] -> 2 stack layers,
    // and glass_shell directly renders glass_surface without inserting top gap padding
    // (4 layers: glass + rim + content + specular).
    let glow_children = with_glow.as_widget().children();
    assert_eq!(glow_children.len(), 2);
    assert_eq!(glow_children[1].children.len(), 4);

    let without_glow: iced::Element<'_, ()> = composer_surface_with_appearance(
        Space::new(),
        None,
        ComposerAppearance {
            glass: Some(none_tokens),
            rim_texture: Some(dummy_rim.clone()),
            ambient_phase: 0.25,
            ..ComposerAppearance::default()
        },
    )
    .into();
    // Without ambient glow, outer container directly forwards glass_surface (4 layers).
    let none_children = without_glow.as_widget().children();
    assert_eq!(none_children.len(), 4);

    let reduced_surface: iced::Element<'_, ()> = composer_surface_with_appearance(
        Space::new(),
        None,
        ComposerAppearance {
            glass: Some(reduced_tokens),
            rim_texture: Some(dummy_rim),
            hovered: true,
            ..ComposerAppearance::default()
        },
    )
    .into();
    // Reduced transparency skips ambient glow and rim texture; hovered adds outer drop halo stack (2 layers),
    // whose inner glass_surface has 2 layers (base + thin specular line).
    let reduced_children = reduced_surface.as_widget().children();
    assert_eq!(reduced_children.len(), 2);
    assert_eq!(reduced_children[0].children.len(), 2);
}
