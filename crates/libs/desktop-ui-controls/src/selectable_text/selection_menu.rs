use super::is_dark_theme;
use iced::{Element, Length, Theme, Color, Background, Border};
use iced::widget::{button, container, column, text};
use crate::text_editor_context_menu::TextContextAction;
pub fn text_context_menu<'a, MenuMessage: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    message: impl Fn(TextContextAction) -> MenuMessage,
) -> Element<'a, MenuMessage> {
    selectable_menu(i18n, true, true, false, message)
}

pub(super) fn selectable_menu<'a, MenuMessage: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    allow_append: bool,
    allow_notes: bool,
    copy_only: bool,
    message: impl Fn(TextContextAction) -> MenuMessage,
) -> Element<'a, MenuMessage> {
    let menu_item = |label: &'static str, action| {
        button(
            container(text(label).size(12))
                .width(Length::Fill)
                .padding([5, 9])
                .align_x(iced::alignment::Horizontal::Left),
        )
        .width(Length::Fill)
        .padding(0)
        .style(chat_context_menu_button_style)
        .on_press(message(action))
    };

    let mut menu = column![menu_item(i18n.__("复制"), TextContextAction::Copy)];
    if allow_append {
        menu = menu.push(menu_item(i18n.__("添加到对话"), TextContextAction::Append));
    }
    if allow_notes {
        menu = menu
            .push(menu_item(i18n.__("添加到备忘录"), TextContextAction::AddToMemos))
            .push(menu_item(i18n.__("添加到便签"), TextContextAction::AddToStickies));
    }
    if !copy_only {
        menu = menu
            .push(menu_item(i18n.__("百度搜索"), TextContextAction::Baidu))
            .push(menu_item(i18n.__("Google 搜索"), TextContextAction::Google))
            .push(menu_item(i18n.__("Bing 搜索"), TextContextAction::Bing));
    }
    container(menu.width(Length::Fixed(148.0)))
        .padding(3)
        .style(chat_context_menu_style)
        .into()
}

pub fn chat_context_menu_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let hovered_bg = if is_dark_theme(theme) {
        Color::from_rgba8(0xFF, 0xFF, 0xFF, 0.05)
    } else {
        Color::from_rgba8(0xEA, 0xED, 0xF1, 0.85)
    };
    let pressed_bg = if is_dark_theme(theme) {
        Color::from_rgba8(0xFF, 0xFF, 0xFF, 0.09)
    } else {
        Color::from_rgba8(0xE2, 0xE6, 0xEB, 0.95)
    };

    iced::widget::button::Style {
        background: match status {
            iced::widget::button::Status::Pressed => Some(Background::Color(pressed_bg)),
            iced::widget::button::Status::Hovered => Some(Background::Color(hovered_bg)),
            _ => None,
        },
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 5.0.into() },
        text_color: theme.palette().text,
        ..Default::default()
    }
}

pub fn chat_context_menu_style(theme: &Theme) -> iced::widget::container::Style {
    let background = if is_dark_theme(theme) {
        Color::from_rgba8(0x22, 0x22, 0x24, 0.98)
    } else {
        Color::from_rgba8(0xF3, 0xF4, 0xF6, 0.98)
    };
    let border = if is_dark_theme(theme) {
        Color::from_rgba8(0x3A, 0x3A, 0x3F, 0.95)
    } else {
        Color::from_rgba8(0xDD, 0xE1, 0xE6, 1.0)
    };

    iced::widget::container::Style {
        background: Some(Background::Color(background)),
        border: Border { width: 1.0, color: border, radius: 8.0.into() },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(if is_dark_theme(theme) { 0.20 } else { 0.08 }),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 10.0,
        },
        ..Default::default()
    }
}
