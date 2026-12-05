//! 验证设置帮助与关闭按钮、复制状态及模态层的主题样式。
//! 复制状态按帮助内容精确匹配，避免无关帮助项错误显示成功反馈。

use desktop_assets::assets::Icon;
use iced::advanced::{layout, renderer::Headless, widget::Tree};
#[derive(Clone)]
enum Message { None, GatewayHealthTick }
use iced::widget::{button, svg, text};
use iced::{Background, Color, Element, Font, Length, Renderer, Size, Theme};

use super::help::{settings_click_help, settings_help_with_details};
use super::tabs::{settings_tab_button, settings_tab_button_with_active_help};

fn background_color(background: Option<Background>) -> Option<Color> {
    match background {
        Some(Background::Color(color)) => Some(color),
        Some(other) => panic!("expected solid color background, got {other:?}"),
        None => None,
    }
}

#[test]
fn settings_close_button_is_a_fixed_square_with_one_child() {
    let element = super::help::settings_close_button(Message::None);
    let size = element.as_widget().size();

    assert_eq!(size.width, Length::Fixed(28.0));
    assert_eq!(size.height, Length::Fixed(28.0));
    assert_eq!(element.as_widget().children().len(), 1);
}

#[test]
fn settings_help_button_keeps_the_preview_out_of_its_layout_size() {
    let element = super::help::settings_help_button(
        text("Configuration guide").into(),
        Message::GatewayHealthTick,
    );
    let size = element.as_widget().size();

    assert_eq!(size.width, Length::Shrink);
    assert_eq!(size.height, Length::Shrink);
    assert_eq!(element.as_widget().children().len(), 2);
}

#[tokio::test]
async fn settings_tab_help_keeps_the_plain_tab_height() {
    let renderer = Renderer::new(Font::DEFAULT, 16.0.into(), Some("tiny-skia")).await.unwrap();
    let limits = layout::Limits::new(Size::ZERO, Size::new(420.0, 440.0));
    let tab_size = |mut tab: Element<'_, Message>| {
        let mut tree = Tree::new(tab.as_widget());
        tab.as_widget_mut().layout(&mut tree, &renderer, &limits).size()
    };
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);

    let plain = tab_size(settings_tab_button("模型", false, Some(Message::None)).into());
    let with_help = tab_size(
        settings_tab_button_with_active_help("模型", true, Message::None, || {
            settings_click_help(text("配置模型").into())
        })
        .into(),
    );
    let with_details = tab_size(
        settings_tab_button_with_active_help("模型", true, Message::None, || {
            settings_help_with_details(text("配置模型").into(), i18n, Message::None)
        })
        .into(),
    );

    assert_eq!(with_help.height, plain.height);
    assert_eq!(with_details.height, plain.height);
    assert!(with_help.width > plain.width);
    assert!(with_details.width > plain.width);
}

#[test]
fn settings_close_icon_style_uses_theme_specific_text_alpha() {
    let dark = super::help::settings_close_icon_style(&Theme::Dark, svg::Status::Idle);
    let light = super::help::settings_close_icon_style(&Theme::Light, svg::Status::Hovered);

    assert_eq!(dark.color, Some(Theme::Dark.palette().text.scale_alpha(0.72)));
    assert_eq!(light.color, Some(Theme::Light.palette().text.scale_alpha(0.82)));
}

#[test]
fn settings_close_button_style_covers_interaction_statuses() {
    let theme = Theme::Dark;
    let palette = theme.extended_palette();

    let active = super::help::settings_close_button_style(&theme, button::Status::Active);
    let hovered = super::help::settings_close_button_style(&theme, button::Status::Hovered);
    let pressed = super::help::settings_close_button_style(&theme, button::Status::Pressed);
    let disabled = super::help::settings_close_button_style(&theme, button::Status::Disabled);

    assert_eq!(background_color(active.background), None);
    assert_eq!(
        background_color(hovered.background),
        Some(palette.background.weak.color.scale_alpha(0.72))
    );
    assert_eq!(
        background_color(pressed.background),
        Some(palette.background.strong.color.scale_alpha(0.82))
    );
    assert_eq!(background_color(disabled.background), None);
    assert_eq!(active.text_color, theme.palette().text);
    assert_eq!(active.border.width, 0.0);
    assert_eq!(active.border.color, Color::TRANSPARENT);
    assert_eq!(active.border.radius, 999.0.into());
}

#[test]
fn settings_help_copy_state_marks_only_matching_content_as_copied() {
    let help_text = "帮助内容\n\n```json\n{\"enabled\":true}\n```";

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&help_text, &mut hasher);
    let matching_hash = std::hash::Hasher::finish(&hasher);

    assert_eq!(
        super::help::settings_help_copy_state(Some(matching_hash), help_text),
        (Icon::Check, "已复制")
    );
    assert_eq!(super::help::settings_help_copy_state(None, help_text), (Icon::Copy, "复制帮助"));
    assert_eq!(
        super::help::settings_help_copy_state(Some(matching_hash), "其他帮助内容"),
        (Icon::Copy, "复制帮助")
    );
}
