//! 智能体目录页面；不读取桌面 App。
use crate::agents_state::AgentsSettingsState;
use crate::{
    catalog,
    message::{AgentsMessage, Event},
};
use desktop_i18n::{I18n, settings_extensions::text as tr};
use desktop_ui_controls::system_settings_common::*;
use iced::{Element, Length, Theme};
use iced::widget::{
    button, column, container, scrollable,
    scrollable::{Direction, Scrollbar},
    text,
};

pub struct Input<'a> {
    pub state: &'a AgentsSettingsState,
    pub catalog: catalog::Input<'a>,
    pub theme: &'a Theme,
    pub frame: usize,
}

pub fn agents_view(mut input: Input<'_>) -> Element<'_, Event> {
    let settings = input.state;
    if !settings.has_catalog_for_display() {
        let status: Element<'_, Event> = if settings.loading {
            crate::shared::configuration_loading(
                I18n::new(input.catalog.locale),
                input.theme,
                input.frame,
            )
        } else {
            button(text(tr(input.catalog.locale, "重新加载")).size(SETTINGS_CONTROL_TEXT_SIZE))
                .padding([8, 14])
                .on_press(Event::Agents(AgentsMessage::Refresh))
                .style(rounded_action_btn_style)
                .into()
        };

        return container(status).center(Length::Fill).into();
    }

    if !settings.config_ready {
        input.catalog.catalog_busy = true;
        if let Some(entries) = settings.catalog_preview.as_deref() {
            input.catalog.entries = entries;
        }
    }

    let mut content = column![
        catalog::controls(input.catalog),
        scrollable(container(catalog::grid(input.catalog)).padding([0, 7]))
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
            .height(Length::Fill),
    ]
    .spacing(14)
    .width(Length::Fill)
    .height(Length::Fill);

    if settings.loading {
        let label = if settings.config_ready {
            "正在刷新提供商 / 模型 / 工具列表 ..."
        } else {
            "正在加载…"
        };
        content = content.push(
            text(tr(input.catalog.locale, label))
                .size(12)
                .style(settings_muted_text_style),
        );
    } else if !settings.config_ready {
        content = content.push(
            button(text(tr(input.catalog.locale, "重新加载")).size(SETTINGS_CONTROL_TEXT_SIZE))
                .padding([8, 14])
                .on_press(Event::Agents(AgentsMessage::Refresh))
                .style(rounded_action_btn_style),
        );
    }

    content.into()
}

pub fn agent_project_options(current: Option<&str>, recent: &[String]) -> Vec<String> {
    let mut options = Vec::new();
    for path in current.into_iter().chain(recent.iter().map(String::as_str)) {
        let path = path.trim();
        if !path.is_empty() && !options.iter().any(|option: &String| option.as_str() == path) {
            options.push(path.to_string());
        }
    }
    options
}

#[cfg(test)]
#[path="agents_view_tests.rs"] mod tests;
