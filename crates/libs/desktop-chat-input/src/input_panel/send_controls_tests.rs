#![allow(unused_imports, dead_code)]

use super::send_controls::{
    bottom_bar, cancel_button, full_access_button, is_dark_theme, permission_access_button_style,
    pool_button, prominent_action_background, prominent_action_foreground, prominent_action_style,
    send_behavior_icon, send_behavior_popover, send_button, stop_action_foreground,
    stop_action_style, workflow_mode_button,
};
use super::send_message::Message;
use super::styles::{
    round_icon_button_style, selector_pill_button_style, square_icon_button_style,
};
use super::surface_styles::composer_selector_button_style;
use desktop_assets::assets::Icon;
use desktop_session::message::chat::request::ChatSendBehavior;
use iced::widget::{Space, button, text};
use iced::{Background, Color, Element, Length, Theme};

fn srgb_to_linear(channel: f32) -> f32 {
    if channel <= 0.03928 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
}

fn relative_luminance(color: Color) -> f32 {
    0.2126 * srgb_to_linear(color.r)
        + 0.7152 * srgb_to_linear(color.g)
        + 0.0722 * srgb_to_linear(color.b)
}

fn contrast_ratio(a: Color, b: Color) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (bright, dark) = if la >= lb { (la, lb) } else { (lb, la) };
    (bright + 0.05) / (dark + 0.05)
}

fn spacer() -> Element<'static, Message> {
    Space::new().into()
}

fn button_background(style: &iced::widget::button::Style) -> Color {
    match style.background.as_ref() {
        Some(Background::Color(color)) => *color,
        other => panic!("expected solid button background, got {other:?}"),
    }
}

#[test]
fn send_behavior_icons_match_each_mode() {
    assert_eq!(send_behavior_icon(ChatSendBehavior::Queue), Icon::ListUl);
    assert_eq!(send_behavior_icon(ChatSendBehavior::StopAndSend), Icon::Square);
    assert_eq!(send_behavior_icon(ChatSendBehavior::Guide), Icon::ChatTextFill);
}

#[test]
fn prominent_action_colors_match_dark_and_light_palettes() {
    assert!(is_dark_theme(&Theme::Dark));
    assert!(!is_dark_theme(&Theme::Light));
    assert_eq!(prominent_action_background(&Theme::Dark), Color::from_rgba8(248, 249, 252, 1.0));
    assert_eq!(prominent_action_background(&Theme::Light), Color::from_rgba8(15, 18, 24, 1.0));
    assert_eq!(prominent_action_foreground(&Theme::Dark), Color::from_rgba8(11, 13, 18, 1.0));
    assert_eq!(prominent_action_foreground(&Theme::Light), Color::WHITE);
}

#[test]
fn send_and_stop_buttons_meet_wcag_contrast_and_toolbar_buttons_default_transparent() {
    for theme in [Theme::Dark, Theme::Light] {
        let send_ratio = contrast_ratio(
            prominent_action_background(&theme),
            prominent_action_foreground(&theme),
        );
        assert!(
            send_ratio >= 4.5,
            "send button contrast in {theme:?} must be >= 4.5, got {send_ratio:.2}"
        );

        let stop = stop_action_style(&theme, button::Status::Active);
        let stop_bg = button_background(&stop);
        let stop_ratio = contrast_ratio(stop_bg, stop_action_foreground(&theme));
        assert!(
            stop_ratio >= 4.5,
            "stop button contrast in {theme:?} must be >= 4.5, got {stop_ratio:.2}"
        );
        assert_eq!(stop.border.radius, 999.0.into());
        assert!(
            stop_bg.r > stop_bg.g && stop_bg.r > stop_bg.b,
            "stop button uses restrained crimson"
        );

        // Unhighlighted toolbar buttons stay transparent and borderless by default.
        let round = round_icon_button_style(&theme, button::Status::Active, true);
        let square = square_icon_button_style(&theme, button::Status::Active, true);
        let pill = selector_pill_button_style(&theme, button::Status::Active, false);
        let selector = composer_selector_button_style(&theme, button::Status::Active, false);
        for (name, style) in
            [("round", round), ("square", square), ("pill", pill), ("selector", selector)]
        {
            assert!(
                style.background.is_none(),
                "{name} toolbar button should default to transparent background in {theme:?}"
            );
            assert_eq!(
                style.border.width, 0.0,
                "{name} toolbar button should have no default border"
            );
        }
    }
}

#[test]
fn prominent_action_style_uses_interaction_colors_when_enabled() {
    let cases = [
        (
            Theme::Dark,
            iced::widget::button::Status::Active,
            Color::from_rgba8(248, 249, 252, 1.0),
            Color::from_rgba8(255, 255, 255, 0.22),
            Color::from_rgba8(11, 13, 18, 1.0),
        ),
        (
            Theme::Dark,
            iced::widget::button::Status::Hovered,
            Color::WHITE,
            Color::from_rgba8(255, 255, 255, 0.30),
            Color::from_rgba8(11, 13, 18, 1.0),
        ),
        (
            Theme::Dark,
            iced::widget::button::Status::Pressed,
            Color::from_rgba8(226, 230, 238, 1.0),
            Color::from_rgba8(255, 255, 255, 0.30),
            Color::from_rgba8(11, 13, 18, 1.0),
        ),
        (
            Theme::Light,
            iced::widget::button::Status::Active,
            Color::from_rgba8(15, 18, 24, 1.0),
            Color::from_rgba8(15, 18, 24, 0.14),
            Color::WHITE,
        ),
        (
            Theme::Light,
            iced::widget::button::Status::Hovered,
            Color::from_rgba8(26, 30, 38, 1.0),
            Color::from_rgba8(15, 18, 24, 0.22),
            Color::WHITE,
        ),
        (
            Theme::Light,
            iced::widget::button::Status::Pressed,
            Color::from_rgba8(9, 11, 16, 1.0),
            Color::from_rgba8(15, 18, 24, 0.22),
            Color::WHITE,
        ),
    ];

    for (theme, status, expected_background, expected_border, expected_text) in cases {
        let style = prominent_action_style(&theme, status, true);

        assert_eq!(button_background(&style), expected_background);
        assert_eq!(style.border.width, 1.0);
        assert_eq!(style.border.color, expected_border);
        assert_eq!(style.text_color, expected_text);
        assert_eq!(style.shadow.blur_radius, 16.0);
        assert_eq!(style.shadow.offset, iced::Vector::new(0.0, 6.0));
    }
}

#[test]
fn prominent_action_style_uses_muted_interaction_colors_when_disabled() {
    let cases = [
        (
            Theme::Dark,
            iced::widget::button::Status::Active,
            Color::from_rgba8(248, 249, 252, 0.16),
            Color::from_rgba8(255, 255, 255, 0.08),
            Color::from_rgba8(248, 249, 252, 0.42),
        ),
        (
            Theme::Dark,
            iced::widget::button::Status::Hovered,
            Color::from_rgba8(248, 249, 252, 0.20),
            Color::from_rgba8(255, 255, 255, 0.08),
            Color::from_rgba8(248, 249, 252, 0.42),
        ),
        (
            Theme::Dark,
            iced::widget::button::Status::Pressed,
            Color::from_rgba8(248, 249, 252, 0.22),
            Color::from_rgba8(255, 255, 255, 0.08),
            Color::from_rgba8(248, 249, 252, 0.42),
        ),
        (
            Theme::Light,
            iced::widget::button::Status::Active,
            Color::from_rgba8(15, 18, 24, 0.10),
            Color::from_rgba8(15, 18, 24, 0.08),
            Color::from_rgba8(15, 18, 24, 0.40),
        ),
        (
            Theme::Light,
            iced::widget::button::Status::Hovered,
            Color::from_rgba8(15, 18, 24, 0.14),
            Color::from_rgba8(15, 18, 24, 0.08),
            Color::from_rgba8(15, 18, 24, 0.40),
        ),
        (
            Theme::Light,
            iced::widget::button::Status::Pressed,
            Color::from_rgba8(15, 18, 24, 0.16),
            Color::from_rgba8(15, 18, 24, 0.08),
            Color::from_rgba8(15, 18, 24, 0.40),
        ),
    ];

    for (theme, status, expected_background, expected_border, expected_text) in cases {
        let style = prominent_action_style(&theme, status, false);

        assert_eq!(button_background(&style), expected_background);
        assert_eq!(style.border.width, 1.0);
        assert_eq!(style.border.color, expected_border);
        assert_eq!(style.text_color, expected_text);
        assert_eq!(style.shadow.blur_radius, 0.0);
        assert_eq!(style.shadow.offset, iced::Vector::new(0.0, 0.0));
    }
}

#[test]
fn prominent_action_styles_treat_disabled_status_as_base_state() {
    for theme in [Theme::Dark, Theme::Light] {
        for enabled in [false, true] {
            let active =
                prominent_action_style(&theme, iced::widget::button::Status::Active, enabled);
            let disabled =
                prominent_action_style(&theme, iced::widget::button::Status::Disabled, enabled);

            assert_eq!(button_background(&disabled), button_background(&active));
            assert_eq!(disabled.border.color, active.border.color);
            assert_eq!(disabled.text_color, active.text_color);
        }

        let active = permission_access_button_style(
            &theme,
            iced::widget::button::Status::Active,
            true,
            true,
        );
        let disabled = permission_access_button_style(
            &theme,
            iced::widget::button::Status::Disabled,
            true,
            true,
        );

        assert_eq!(button_background(&disabled), button_background(&active));
        assert_eq!(disabled.border.color, active.border.color);
        assert_eq!(disabled.text_color, active.text_color);
    }
}

#[test]
fn permission_access_style_delegates_to_square_style_when_inactive() {
    for theme in [Theme::Dark, Theme::Light] {
        for enabled in [true, false] {
            for status in [
                iced::widget::button::Status::Active,
                iced::widget::button::Status::Hovered,
                iced::widget::button::Status::Pressed,
                iced::widget::button::Status::Disabled,
            ] {
                let actual = permission_access_button_style(&theme, status, enabled, false);
                let expected = square_icon_button_style(&theme, status, enabled);

                assert_eq!(actual.background, expected.background);
                assert_eq!(actual.border.width, expected.border.width);
                assert_eq!(actual.border.color, expected.border.color);
                assert_eq!(actual.text_color, expected.text_color);
                assert_eq!(actual.shadow.color, expected.shadow.color);
                assert_eq!(actual.shadow.offset, expected.shadow.offset);
                assert_eq!(actual.shadow.blur_radius, expected.shadow.blur_radius);
            }
        }
    }
}

#[test]
fn permission_access_style_highlights_active_state_for_both_themes() {
    let cases = [
        (
            Theme::Dark,
            iced::widget::button::Status::Active,
            Color::from_rgba8(248, 249, 252, 1.0),
            Color::from_rgba8(255, 255, 255, 0.22),
            Color::from_rgba8(11, 13, 18, 1.0),
        ),
        (
            Theme::Dark,
            iced::widget::button::Status::Hovered,
            Color::WHITE,
            Color::from_rgba8(255, 255, 255, 0.22),
            Color::from_rgba8(11, 13, 18, 1.0),
        ),
        (
            Theme::Dark,
            iced::widget::button::Status::Pressed,
            Color::from_rgba8(226, 230, 238, 1.0),
            Color::from_rgba8(255, 255, 255, 0.22),
            Color::from_rgba8(11, 13, 18, 1.0),
        ),
        (
            Theme::Light,
            iced::widget::button::Status::Active,
            Color::from_rgba8(15, 18, 24, 1.0),
            Color::from_rgba8(15, 18, 24, 0.14),
            Color::WHITE,
        ),
        (
            Theme::Light,
            iced::widget::button::Status::Hovered,
            Color::from_rgba8(26, 30, 38, 1.0),
            Color::from_rgba8(15, 18, 24, 0.14),
            Color::WHITE,
        ),
        (
            Theme::Light,
            iced::widget::button::Status::Pressed,
            Color::from_rgba8(9, 11, 16, 1.0),
            Color::from_rgba8(15, 18, 24, 0.14),
            Color::WHITE,
        ),
    ];

    for (theme, status, expected_background, expected_border, expected_text) in cases {
        let enabled = permission_access_button_style(&theme, status, true, true);
        let disabled_flag = permission_access_button_style(&theme, status, false, true);

        assert_eq!(button_background(&enabled), expected_background);
        assert_eq!(button_background(&disabled_flag), expected_background);
        assert_eq!(enabled.border.color, expected_border);
        assert_eq!(disabled_flag.border.color, expected_border);
        assert_eq!(enabled.text_color, expected_text);
        assert_eq!(disabled_flag.text_color, expected_text);
        assert_eq!(enabled.shadow.blur_radius, 16.0);
        assert_eq!(disabled_flag.shadow.blur_radius, 16.0);
    }
}

#[test]
fn pool_button_constructs_disabled_simple_and_task_mode_branches() {
    let disabled_without_task_mode = pool_button(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        false,
        false,
        String::new(),
        "1".into(),
        "auto".into(),
        None,
    );
    let disabled = pool_button(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        false,
        true,
        String::new(),
        "1".into(),
        "auto".into(),
        None,
    );
    let simple = pool_button(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        true,
        false,
        "task".into(),
        "1".into(),
        "auto".into(),
        None,
    );
    let task_mode = pool_button(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        true,
        true,
        "task".into(),
        "5".into(),
        "provider/model".into(),
        Some(vw_api_chat_identity::ReasoningEffortDto::High),
    );

    assert_eq!(disabled_without_task_mode.as_widget().children().len(), 2);
    assert_eq!(disabled.as_widget().children().len(), 2);
    assert_eq!(simple.as_widget().children().len(), 2);
    assert_eq!(task_mode.as_widget().children().len(), 2);
}

#[test]
fn full_access_button_constructs_disabled_enabled_and_active_variants() {
    for element in [
        full_access_button(
            desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
            false,
            false,
        ),
        full_access_button(
            desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
            true,
            false,
        ),
        full_access_button(
            desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
            true,
            true,
        ),
        full_access_button(
            desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
            false,
            true,
        ),
    ] {
        assert_eq!(element.as_widget().children().len(), 2);
    }
}

#[test]
fn workflow_mode_button_constructs_inactive_and_active_variants() {
    for element in [
        workflow_mode_button(
            desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
            false,
        ),
        workflow_mode_button(
            desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
            true,
        ),
    ] {
        assert_eq!(element.as_widget().children().len(), 2);
    }
}

#[test]
fn cancel_button_constructs_every_animation_phase() {
    for submit_anim in [0, 2, 4, u8::MAX] {
        let element = cancel_button(
            desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
            submit_anim,
        );

        assert_eq!(element.as_widget().children().len(), 2);
    }
}

#[test]
fn send_behavior_popover_constructs_all_selected_options() {
    for behavior in
        [ChatSendBehavior::Queue, ChatSendBehavior::StopAndSend, ChatSendBehavior::Guide]
    {
        let element = send_behavior_popover(
            desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
            behavior,
        );

        assert_eq!(element.as_widget().size().width, Length::Fixed(320.0));
        assert_eq!(element.as_widget().children().len(), 3);
    }
}

#[test]
fn bottom_bar_places_optional_prefix_utility_and_action_controls() {
    let normal = bottom_bar(
        Some(spacer()),
        Some(spacer()),
        Some(spacer()),
        Some(spacer()),
        Some(spacer()),
        button(text("model")).into(),
        button(text("usage")).into(),
        button(text("attach")).into(),
        None,
        Some(spacer()),
        Some(spacer()),
        Some(spacer()),
        false,
    )
    .view();
    let children = normal.as_widget().children();

    assert_eq!(normal.as_widget().size().width, Length::Fill);
    assert_eq!(children.len(), 3);
    assert_eq!(children[1].children.len(), 5);
    assert_eq!(children[2].children.len(), 5);
}

#[test]
fn bottom_bar_keeps_minimal_non_task_utility_and_attachment_clusters() {
    let normal = bottom_bar::<Message>(
        None,
        None,
        None,
        None,
        None,
        button(text("model")).into(),
        button(text("usage")).into(),
        button(text("attach")).into(),
        None,
        None,
        None,
        None,
        false,
    )
    .view();
    let children = normal.as_widget().children();

    assert_eq!(children.len(), 3);
    assert!(children[1].children.is_empty());
    assert_eq!(children[2].children.len(), 2);
}

#[test]
fn bottom_bar_task_mode_keeps_pool_and_omits_send_actions() {
    let task_mode = bottom_bar(
        None,
        None,
        None,
        None,
        Some(spacer()),
        button(text("model")).into(),
        button(text("usage")).into(),
        button(text("attach")).into(),
        None,
        Some(spacer()),
        Some(spacer()),
        Some(spacer()),
        true,
    )
    .view();
    let children = task_mode.as_widget().children();

    assert_eq!(task_mode.as_widget().size().width, Length::Fill);
    assert_eq!(children.len(), 3);
    assert_eq!(children[2].children.len(), 3);
}

#[test]
fn bottom_bar_task_mode_without_pool_keeps_usage_model_and_attachment() {
    let task_mode = bottom_bar(
        None,
        None,
        None,
        None,
        Some(spacer()),
        button(text("model")).into(),
        button(text("usage")).into(),
        button(text("attach")).into(),
        None,
        None,
        Some(spacer()),
        Some(spacer()),
        true,
    )
    .view();
    let children = task_mode.as_widget().children();

    assert_eq!(children.len(), 3);
    assert_eq!(children[2].children.len(), 2);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn compact_toolbar_wraps_without_squeezing_individual_buttons() {
    use iced::Size;
    use iced::advanced::{Layout, layout, renderer::Headless, widget::Tree};

    let renderer =
        iced::Renderer::new(iced::Font::DEFAULT, 14.0.into(), Some("tiny-skia")).await.unwrap();
    let side = super::surface_styles::BOTTOM_BAR_ICON_BUTTON_SIZE;
    let icon = || -> Element<'static, ()> { Space::new().width(side).height(side).into() };
    let mut bar = super::composer::Toolbar::desktop(
        Some(icon()),
        [icon(), icon()],
        [icon(), icon(), icon(), icon()],
    )
    .compact()
    .view();
    let mut tree = Tree::new(bar.as_widget());
    for (width, rows) in [(300.0, 1), (220.0, 2), (300.0, 1)] {
        let limits = layout::Limits::new(Size::ZERO, Size::new(width, 400.0));
        let node = bar.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let strip = Layout::new(&node).children().next().unwrap();
        let buttons = strip.children().map(|child| child.bounds()).collect::<Vec<_>>();
        assert_eq!(buttons.len(), 7);
        assert!(
            buttons.iter().all(|b| {
                b.width == side && b.height == side && b.x >= 0.0 && b.x + side <= width
            })
        );
        assert_eq!(1 + buttons.windows(2).filter(|pair| pair[0].y != pair[1].y).count(), rows);
    }
}
