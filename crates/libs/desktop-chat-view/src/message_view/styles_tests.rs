use super::markdown::{MarkdownBlock, MarkdownBlockKind, markdown_block_font};
use super::markdown_code::{
    code_block_header_divider_style, code_block_style, code_block_style_with_tokens,
    code_block_view,
};
use super::permission_card::{
    pending_permission_badge_style, permission_card_surface_style,
    permission_card_surface_style_with_tokens,
};
use super::styles::{
    ASSISTANT_BLOCK_SPACING, ASSISTANT_HEADER_BODY_SPACING, COMPACT_ACTION_BUTTON_RADIUS,
    MARKDOWN_BLOCK_SPACING, MESSAGE_META_TEXT_SIZE, MESSAGE_TEXT_SIZE,
    PROCESSING_DURATION_TEXT_SIZE, THINK_BLOCK_CONTENT_SPACING, THINK_META_TEXT_SIZE,
    THINK_STATUS_TEXT_SIZE, glass_card_surface_style, glass_elevated_surface_style, is_dark_theme,
    message_action_button_style, message_action_icon_color, message_body_text_color,
    message_meta_text_color, message_surface_style, message_surface_style_with_tokens,
    message_text_line_height, processing_duration_text_color, subtle_card_shadow,
    think_block_text_color, thinking_status_text, tool_progress_dot_style,
    user_bubble_specular_tokens,
};
use super::think_block::{think_block_card_style, think_block_card_style_with_tokens};
use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};
use desktop_ui_controls::mermaid::ExportFormat;
use iced::widget::{button, svg, text};
use iced::{Background, Color, Font, Gradient, Theme, theme::Palette};

fn linear_gradient_stops(background: Option<Background>) -> Vec<Color> {
    match background {
        Some(Background::Gradient(Gradient::Linear(linear))) => {
            linear.stops.into_iter().flatten().map(|stop| stop.color).collect()
        }
        other => panic!("expected linear gradient background, got {other:?}"),
    }
}

fn composite_over(fg: Color, bg: Color) -> Color {
    let a = fg.a.clamp(0.0, 1.0);
    Color {
        r: fg.r * a + bg.r * (1.0 - a),
        g: fg.g * a + bg.g * (1.0 - a),
        b: fg.b * a + bg.b * (1.0 - a),
        a: 1.0,
    }
}

fn relative_luminance(color: Color) -> f32 {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
}

#[test]
fn dark_theme_detection_tracks_palette_background() {
    assert!(is_dark_theme(&Theme::Dark));
    assert!(!is_dark_theme(&Theme::Light));
}

#[test]
fn message_colors_are_distinct_for_user_and_assistant() {
    assert_ne!(
        message_body_text_color(&Theme::Light, true),
        message_body_text_color(&Theme::Light, false)
    );
    assert_ne!(
        message_meta_text_color(&Theme::Dark, true),
        message_meta_text_color(&Theme::Dark, false)
    );
}

#[test]
fn subtle_shadow_is_stronger_in_dark_theme() {
    let light = subtle_card_shadow(&Theme::Light);
    let dark = subtle_card_shadow(&Theme::Dark);

    assert!(dark.color.a > light.color.a);
    assert_eq!(dark.offset, light.offset);
    assert_eq!(dark.blur_radius, light.blur_radius);
}

#[test]
fn thinking_status_text_builds_for_empty_label() {
    let _ = thinking_status_text("", 1234, 2);
    assert_ne!(think_block_text_color(&Theme::Light), think_block_text_color(&Theme::Dark));
}

#[test]
fn message_text_line_height_returns_expected_value() {
    assert_eq!(message_text_line_height(), iced::widget::text::LineHeight::Relative(1.52));
}

#[test]
fn style_constants_have_expected_values() {
    assert_eq!(MESSAGE_TEXT_SIZE, 15.0);
    assert_eq!(MESSAGE_META_TEXT_SIZE, 13.0);
    assert_eq!(PROCESSING_DURATION_TEXT_SIZE, 14.0);
    assert_eq!(THINK_STATUS_TEXT_SIZE, 12.0);
    assert_eq!(THINK_META_TEXT_SIZE, 12.0);
    assert_eq!(COMPACT_ACTION_BUTTON_RADIUS, 5.0);
    assert_eq!(ASSISTANT_BLOCK_SPACING, 12.0);
    assert_eq!(ASSISTANT_HEADER_BODY_SPACING, 10.0);
    assert_eq!(MARKDOWN_BLOCK_SPACING, 8.0);
    assert_eq!(THINK_BLOCK_CONTENT_SPACING, 6.0);
}

#[test]
fn message_actions_remain_accessible_with_subtle_idle_style() {
    for theme in [Theme::Light, Theme::Dark] {
        let idle = message_action_button_style(&theme, button::Status::Active, true);
        let hovered = message_action_button_style(&theme, button::Status::Hovered, true);
        let pressed = message_action_button_style(&theme, button::Status::Pressed, true);
        assert!(idle.background.is_none());
        assert_eq!(idle.border.width, 0.0);
        assert!(hovered.background.is_some());
        assert_eq!(hovered.border.width, 1.0);
        assert!(pressed.background.is_some());

        let idle_icon = message_action_icon_color(&theme, svg::Status::Idle, false, true, false);
        let hovered_icon =
            message_action_icon_color(&theme, svg::Status::Hovered, false, true, false);
        assert!(idle_icon.a < hovered_icon.a);
        assert_eq!(idle_icon, message_meta_text_color(&theme, false));
        assert_eq!(
            message_action_icon_color(&theme, svg::Status::Idle, true, true, false),
            theme.extended_palette().success.base.color
        );
    }
}

#[test]
fn processing_duration_colors_adapt_to_light_and_dark_themes() {
    let light_text = processing_duration_text_color(&Theme::Light);
    let dark_text = processing_duration_text_color(&Theme::Dark);

    assert_eq!(light_text, Theme::Light.palette().text.scale_alpha(0.52));
    assert_eq!(dark_text, Theme::Dark.palette().text.scale_alpha(0.58));
}

#[test]
fn message_body_text_color_alpha_is_correct_per_branch() {
    assert!((message_body_text_color(&Theme::Light, true).a - 0.90).abs() < 1e-6);
    assert!((message_body_text_color(&Theme::Light, false).a - 0.88).abs() < 1e-6);
    assert!((message_body_text_color(&Theme::Dark, true).a - 0.96).abs() < 1e-6);
    assert!((message_body_text_color(&Theme::Dark, false).a - 0.91).abs() < 1e-6);
}

#[test]
fn message_meta_text_color_alpha_is_correct_per_branch() {
    assert!((message_meta_text_color(&Theme::Dark, true).a - 0.50).abs() < 1e-6);
    assert!((message_meta_text_color(&Theme::Dark, false).a - 0.46).abs() < 1e-6);
    assert!((message_meta_text_color(&Theme::Light, false).a - 0.48).abs() < 1e-6);
    let light_user = message_meta_text_color(&Theme::Light, true);
    let expected = Theme::Light.extended_palette().secondary.base.text.scale_alpha(0.72);
    assert!((light_user.a - expected.a).abs() < 1e-6);
    assert_eq!(light_user.r, expected.r);
    assert_eq!(light_user.g, expected.g);
    assert_eq!(light_user.b, expected.b);
}

#[test]
fn think_block_text_color_is_valid_in_both_themes() {
    assert!(think_block_text_color(&Theme::Light).a > 0.0);
    assert!(think_block_text_color(&Theme::Dark).a > 0.0);
}

#[test]
fn thinking_status_text_builds_for_non_empty_label() {
    let _ = thinking_status_text("thinking", 9999, 0);
    let _ = thinking_status_text("思考中", 9999, 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn thinking_status_spinner_matches_title_height_and_center() {
    use iced::advanced::renderer::{Headless, Renderer as _, Style};
    use iced::advanced::{Layout, layout, mouse, widget::Tree};
    use iced::{Font, Pixels, Rectangle, Size};

    let mut renderer = iced::Renderer::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia headless renderer should be available");
    let viewport = Rectangle::with_size(Size::new(120.0, 24.0));
    let limits = layout::Limits::new(Size::ZERO, viewport.size());
    for (frame, theme) in [(0, Theme::Light), (5, Theme::Dark)] {
        let mut title = thinking_status_text("思考中", 9999, frame);
        let mut tree = Tree::new(title.as_widget());
        let node = title.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let layout = Layout::new(&node);
        let mut children = layout.children();
        let spinner = children.next().expect("spinner").bounds();
        let label = children.next().expect("first title character").bounds();
        assert_eq!(spinner.height, THINK_STATUS_TEXT_SIZE);
        assert!((spinner.center_y() - label.center_y()).abs() < 0.01);

        renderer.reset(viewport);
        title.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &Style::default(),
            layout,
            mouse::Cursor::Unavailable,
            &viewport,
        );
        let pixels = renderer.screenshot(Size::new(120, 24), 1.0, theme.palette().background);
        let background = &pixels[pixels.len() - 4..];
        let spinner_width = spinner.width.ceil() as usize * 4;
        assert!(
            pixels.as_chunks::<{ 120 * 4 }>().0.iter().any(|row| {
                row[..spinner_width].as_chunks::<4>().0.iter().any(|pixel| pixel != background)
            }),
            "spinner should render in {theme:?}"
        );
    }
}

#[test]
fn dark_theme_detection_treats_exact_threshold_as_light() {
    let at_threshold = Theme::custom(
        "threshold",
        Palette { background: Color::from_rgb(0.5, 0.5, 0.5), ..Palette::LIGHT },
    );
    let below_threshold = Theme::custom(
        "below-threshold",
        Palette { background: Color::from_rgb(0.49, 0.5, 0.5), ..Palette::LIGHT },
    );

    assert!(!is_dark_theme(&at_threshold));
    assert!(is_dark_theme(&below_threshold));
}

#[test]
fn user_bubble_surface_uses_glass_hairline_radius_shadow_and_readable_contrast() {
    for theme in [Theme::Light, Theme::Dark] {
        let user = message_surface_style(&theme, true, false);
        let stops = linear_gradient_stops(user.background);
        assert_eq!(stops.len(), 2);
        assert_eq!(user.border.width, 1.0);
        assert_eq!(user.border.radius, 16.0.into());
        assert!(user.border.color.a > 0.0);
        assert!(user.shadow.blur_radius > 0.0);
        assert!(user.shadow.color.a > 0.0);

        // Verify composited user bubble keeps clear luminance contrast against body text.
        let canvas = theme.palette().background;
        let composited_bg = composite_over(stops[0], canvas);
        let text_color = composite_over(message_body_text_color(&theme, true), composited_bg);
        let lum_diff = (relative_luminance(text_color) - relative_luminance(composited_bg)).abs();
        assert!(lum_diff > 0.50, "user bubble text contrast too low for {theme:?}: {lum_diff}");

        let assistant = message_surface_style(&theme, false, false);
        assert!(assistant.background.is_none());
        assert_eq!(assistant.border.width, 0.0);
        assert_eq!(assistant.shadow.blur_radius, 0.0);

        let reduced_tokens = resolve_glass_tokens(
            &theme,
            None,
            VisualQualityMode::ReducedTransparency,
            false,
            false,
        );
        let reduced_user =
            message_surface_style_with_tokens(&theme, true, false, Some(&reduced_tokens));
        let reduced_stops = linear_gradient_stops(reduced_user.background);
        assert!(reduced_stops[0].a >= 0.96);
        assert!(reduced_user.border.color.a >= 0.16);
    }

    let default_specular = user_bubble_specular_tokens(&Theme::Dark, None);
    assert!(default_specular.specular_top.a > 0.0);

    let mut disabled =
        resolve_glass_tokens(&Theme::Dark, None, VisualQualityMode::Ultra, false, false);
    disabled.specular_top = Color::TRANSPARENT;
    assert_eq!(user_bubble_specular_tokens(&Theme::Dark, Some(&disabled)).specular_top.a, 0.0);
}

#[test]
fn code_think_change_and_permission_cards_use_unified_glass_hairlines() {
    for theme in [Theme::Light, Theme::Dark] {
        let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Ultra, false, false);

        let code = code_block_style(&theme);
        let code_with_tokens = code_block_style_with_tokens(&theme, Some(&tokens));
        assert_eq!(linear_gradient_stops(code.background).len(), 2);
        assert_eq!(linear_gradient_stops(code_with_tokens.background).len(), 2);
        assert_eq!(code.border.width, 1.0);
        assert_eq!(code.border.radius, 8.0.into());
        assert!(code.shadow.blur_radius > 0.0);
        assert!(code_block_header_divider_style(&theme).background.is_some());

        let think = think_block_card_style(&theme);
        let think_with_tokens = think_block_card_style_with_tokens(&theme, Some(&tokens));
        assert_eq!(linear_gradient_stops(think.background).len(), 2);
        assert_eq!(linear_gradient_stops(think_with_tokens.background).len(), 2);
        assert_eq!(think.border.width, 1.0);
        assert_eq!(think.border.radius, 12.0.into());

        let change_card = glass_card_surface_style(&theme, 12.0);
        let change_preview = glass_elevated_surface_style(&theme, 12.0);
        assert_eq!(linear_gradient_stops(change_card.background).len(), 2);
        assert_eq!(linear_gradient_stops(change_preview.background).len(), 2);
        assert_eq!(change_card.border.width, 1.0);
        assert_eq!(change_preview.border.width, 1.0);
        assert!(change_preview.shadow.blur_radius >= change_card.shadow.blur_radius);

        let permission_active = permission_card_surface_style(&theme, true);
        let permission_idle =
            permission_card_surface_style_with_tokens(&theme, false, Some(&tokens));
        assert_eq!(linear_gradient_stops(permission_active.background).len(), 2);
        assert_eq!(linear_gradient_stops(permission_idle.background).len(), 2);
        assert_eq!(permission_active.border.width, 1.0);
        assert_eq!(permission_active.border.radius, 14.0.into());
        assert_ne!(permission_active.border.color, permission_idle.border.color);

        let badge = pending_permission_badge_style(&theme);
        assert!(badge.background.is_some());
        assert_eq!(badge.border.width, 1.0);
        assert_eq!(badge.border.radius, 999.0.into());

        let dot = tool_progress_dot_style(&theme);
        assert!(dot.background.is_some());
        assert_eq!(dot.border.radius, 999.0.into());
        assert!(dot.shadow.blur_radius > 0.0);
    }
}

#[test]
fn code_block_keeps_non_ascii_labels_off_monospace_font() {
    let ascii_block = MarkdownBlock {
        kind: MarkdownBlockKind::CodeBlock(Some("rust".to_string())),
        text: "let x = 1;".to_string(),
        inline: Vec::new(),
    };
    let cjk_block = MarkdownBlock {
        kind: MarkdownBlockKind::CodeBlock(Some("rust".to_string())),
        text: "// 中文注释\nlet x = 1;".to_string(),
        inline: Vec::new(),
    };

    assert_eq!(markdown_block_font(&ascii_block), Font::MONOSPACE);
    assert_ne!(markdown_block_font(&cjk_block), Font::MONOSPACE);

    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let view = code_block_view(
        i18n,
        false,
        || (),
        Option::<fn(ExportFormat) -> ()>::None,
        None,
        "// 中文代码",
        text("// 中文代码").into(),
    );
    std::hint::black_box(view);
}

#[test]
fn wechat_uses_bubbles_and_qq2009_uses_plain_transcript() {
    let wechat = Theme::custom(
        "微信 经典绿".to_string(),
        Palette { background: Color::from_rgb8(0xf5, 0xf5, 0xf5), ..Palette::LIGHT },
    );
    let wechat_user = message_surface_style(&wechat, true, false);
    let wechat_bot = message_surface_style(&wechat, false, false);
    let user_stops = linear_gradient_stops(wechat_user.background);
    let bot_stops = linear_gradient_stops(wechat_bot.background);
    assert!(user_stops[0].g > user_stops[0].r && user_stops[0].g > user_stops[0].b);
    assert_eq!(wechat_user.border.radius, 5.0.into());
    assert!(bot_stops[0].r > 0.98 && bot_stops[0].g > 0.98 && bot_stops[0].b > 0.98);
    assert_eq!(wechat_bot.border.radius, 5.0.into());

    let qq = Theme::custom(
        "QQ 2009 经典蔚蓝".to_string(),
        Palette { background: Color::from_rgb8(0xe6, 0xf4, 0xff), ..Palette::LIGHT },
    );
    let qq_user = message_surface_style(&qq, true, false);
    let qq_bot = message_surface_style(&qq, false, false);
    assert!(qq_user.background.is_none());
    assert!(qq_bot.background.is_none());
    assert!(!super::styles::should_show_user_bubble_specular(&qq));
}

#[test]
fn wechat_preserves_space_for_tools_and_uses_the_same_color_for_tail_and_body() {
    use super::skin_rows::wechat_width;
    use super::styles::{message_surface_contract_for_theme, wechat_bubble_color};

    for (name, palette, dark) in [
        ("微信 经典绿", Palette::LIGHT, false),
        ("微信 暗夜绿", Palette::DARK, true),
    ] {
        let theme = Theme::custom(name.to_owned(), palette);
        for sent in [true, false] {
            let contract = message_surface_contract_for_theme(&theme, sent);
            assert_eq!(contract.width, iced::Length::Fill);
            let stops = linear_gradient_stops(message_surface_style(&theme, sent, false).background);
            assert_eq!(stops[0], wechat_bubble_color(sent, dark));
            assert_eq!(wechat_width("tool", sent, true, false, contract.max_width), None);
            assert_eq!(wechat_width("file", sent, false, true, contract.max_width), Some(560.0));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn wechat_editor_and_reply_use_the_space_between_avatar_and_opposite_edge() {
    use super::skin_rows::MessageRow;
    use super::styles::{ChatSkinKind, message_surface_contract_for_theme};
    use iced::advanced::{Layout, layout, renderer::Headless, widget::Tree};
    use iced::widget::{column, container, text_editor};
    use iced::{Pixels, Size};

    let renderer = iced::Renderer::new(Font::DEFAULT, Pixels(15.0), Some("tiny-skia"))
        .await
        .expect("headless renderer");
    let theme = Theme::custom("微信 暗夜绿".to_owned(), Palette::DARK);
    let editors = [text_editor::Content::with_text("投递任务到工作台")];
    for (sent, available, cap) in
        [(true, 800.0, 180.0), (true, 240.0, 560.0), (false, 800.0, 560.0)]
    {
        let surface = message_surface_contract_for_theme(&theme, sent);
        let body = super::text::message_editor_body(&editors, 0, Color::WHITE).unwrap();
        let bubble =
            container(column![body]).width(surface.width).padding(surface.padding).max_width(cap);
        let mut view = MessageRow {
            bubble_inner: bubble.into(),
            meta: None,
            badge: None,
            actions: Vec::new(),
            is_user: sent,
        }
        .view(
            Some(ChatSkinKind::Wechat),
            true,
            desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        );
        let limits = layout::Limits::new(Size::ZERO, Size::new(available, 900.0));
        let mut tree = Tree::new(view.as_widget());
        let node = view.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let line = Layout::new(&node).children().next().unwrap();
        let slot = line.children().nth(if sent { 0 } else { 3 }).unwrap();
        let surface = slot.children().next().unwrap();
        let expected = (available - 51.0).min(cap);
        assert_eq!(surface.bounds().width, expected);
        assert_eq!(surface.children().next().unwrap().bounds().width, expected - 24.0);
    }
}
