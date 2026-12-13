pub use desktop_ui_controls::system_settings_common::{
    settings_text_editor_style as editor_style,
};
use desktop_ui_controls::single_line_label::TwoLineLabel;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{Button, container, text, tooltip};
use crate::message::Event;

pub(crate) fn card_description(description: &str, checked: bool) -> iced::Element<'static, Event> {
    let alpha = if checked { 0.72 } else { 0.66 };
    container(TwoLineLabel::new(description.to_owned(), 12.0))
        .style(move |theme: &Theme| container::Style {
            text_color: Some(theme.palette().text.scale_alpha(alpha)),
            ..Default::default()
        })
        .into()
}

pub(crate) fn with_card_tooltip<'a>(
    card: Button<'a, Event>,
    description: &'a str,
) -> iced::Element<'a, Event> {
    if description.trim().is_empty() {
        return card.into();
    }
    let details = text(description)
        .size(12)
        .shaping(text::Shaping::Advanced)
        .wrapping(text::Wrapping::WordOrGlyph);
    tooltip(card, container(details).max_width(360), tooltip::Position::Bottom)
        .gap(6)
        .padding(10)
        .style(tooltip_dark_style)
        .into()
}

pub(crate) fn configuration_loading(
    i18n: desktop_i18n::I18n,
    theme: &Theme,
    frame: usize,
) -> iced::Element<'static, Event> {
    use desktop_ui_controls::status_animation::session_spinner;
    use desktop_ui_controls::system_settings_common::{
        SETTINGS_CONTROL_TEXT_SIZE, settings_muted_text_style,
    };
    use iced::widget::{column, text};

    column![
        session_spinner(frame, 64.0, theme.palette().text),
        text(i18n.__("正在加载…"))
            .size(SETTINGS_CONTROL_TEXT_SIZE)
            .style(settings_muted_text_style),
    ]
    .align_x(iced::Alignment::Center)
    .spacing(12)
    .into()
}

pub fn agent_tab_button(label: &str, selected: bool, message: Event) -> Button<'_, Event> {
    desktop_ui_controls::system_settings_common::settings_tab_button(label, selected, Some(message))
}

use iced::{Theme, Background, Color, Border};
use crate::state::{DelegateAgentSettingsEntry, AgentSettingsEntryKind};
pub fn is_dark_theme(theme: &Theme) -> bool {
    let background = theme.palette().background;
    background.r + background.g + background.b < 1.5
}

pub fn agent_sidebar_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    is_selected: bool,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    let background = if is_selected {
        Some(Background::Color(if is_dark {
            theme.palette().primary.scale_alpha(0.14)
        } else {
            theme.palette().primary.scale_alpha(0.07)
        }))
    } else {
        match status {
            iced::widget::button::Status::Hovered => Some(Background::Color(if is_dark {
                palette.background.weak.color.scale_alpha(0.64)
            } else {
                Color::WHITE.scale_alpha(0.74)
            })),
            iced::widget::button::Status::Pressed => Some(Background::Color(if is_dark {
                palette.background.strong.color.scale_alpha(0.84)
            } else {
                palette.background.weak.color.scale_alpha(0.90)
            })),
            _ => Some(Background::Color(if is_dark {
                palette.background.base.color.scale_alpha(0.32)
            } else {
                Color::WHITE.scale_alpha(0.50)
            })),
        }
    };

    let border_color = if is_selected {
        theme.palette().primary.scale_alpha(if is_dark { 0.30 } else { 0.20 })
    } else if matches!(
        status,
        iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
    ) {
        if is_dark {
            palette.background.strong.color.scale_alpha(0.84)
        } else {
            Color::from_rgba8(15, 23, 42, 0.08)
        }
    } else if is_dark {
        palette.background.strong.color.scale_alpha(0.54)
    } else {
        Color::from_rgba8(15, 23, 42, 0.06)
    };

    iced::widget::button::Style {
        background,
        text_color: theme.palette().text,
        border: Border { width: 1.0, color: border_color, radius: 14.0.into() },
        ..Default::default()
    }
}

pub fn entry_kind_label(entry: &DelegateAgentSettingsEntry) -> &'static str {
    match entry.kind {
        AgentSettingsEntryKind::Main
        | AgentSettingsEntryKind::Butler
        | AgentSettingsEntryKind::BuiltinSpecialist => "内建 Agent",
        AgentSettingsEntryKind::BuiltinWorker => "内建 Worker",
        AgentSettingsEntryKind::Custom if entry.builtin => "官方 Agent",
        AgentSettingsEntryKind::Custom => "自定义",
    }
}

pub fn section_card<'a>(title: &'a str, description: &'a str) -> iced::widget::Container<'a, Event> { desktop_ui_controls::system_settings_common::settings_section_card(title, description) }
pub fn selected_entry<'a>(draft: Option<&'a DelegateAgentSettingsEntry>, entries: &'a [DelegateAgentSettingsEntry], selected: &str) -> Option<&'a DelegateAgentSettingsEntry> { draft.or_else(|| entries.iter().find(|entry| entry.key == selected).or_else(|| entries.first())) }
pub fn detail_tab_button<'a>(label: &'a str, key: &'a str, active_key: &'a str) -> iced::Element<'a, Event> { agent_tab_button(label, key == active_key, Event::Agents(crate::message::AgentsMessage::DetailTabSelected(key.to_string()))).into() }
