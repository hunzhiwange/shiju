use super::shared::editor_style;
use crate::help::settings_hover_help_label;
use crate::message::{AgentsMessage, Event};
use crate::state::DelegateAgentSettingsEntry;
use desktop_i18n::{I18n, settings_extensions::text as tr};
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, settings_field_label, settings_group_card,
};
use desktop_ui_controls::text_editor_key_repeat::repeatable_text_editor;
use iced::widget::{column, container};
use iced::{Element, Length};
pub fn view<'a>(input: Input<'a>, entry: &'a DelegateAgentSettingsEntry) -> Element<'a, Event> {
    let i18n = I18n::new(input.locale);
    let prompt_label = tr(input.locale, "提示词内容");
    let system_prompt_editor = repeatable_text_editor(&entry.system_prompt_editor)
        .placeholder(tr(input.locale, "为该代理定义专用系统提示词 ..."))
        .on_action({
            let key = entry.key.clone();
            move |action| Event::Agents(AgentsMessage::SystemPromptAction(key.clone(), action))
        })
        .font(iced::Font::DEFAULT)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .height(Length::Fixed(260.0))
        .padding(SETTINGS_CONTROL_PADDING)
        .style(editor_style);
    let system_prompt_editor = desktop_ui_controls::selectable_text::with_text_area_menu(
        i18n, &entry.system_prompt_editor, system_prompt_editor,
    );

    settings_group_card(
        column![
            settings_hover_help_label(
                input.help,
                i18n,
                input.theme,
                prompt_label,
                settings_field_label(prompt_label),
                tr(input.locale, "多行系统提示，将作为该 Agent 的专用角色提示。"),
            )
            .wrap(),
            container(system_prompt_editor).width(Length::Fill),
        ]
        .spacing(8),
    )
    .padding([14, 0])
    .into()
}

pub struct Input<'a> {
    pub help: crate::help::Renderer,
    pub locale: config_ui::DesktopLocale,
    pub theme: &'a iced::Theme,
}
