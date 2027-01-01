use crate::app::{App, Message};
use crate::app::message::SettingsMessage;
use desktop_settings_agents::dialogue_flow_message::Message as Local;
use desktop_settings_agents::dialogue_flow_inputs::View;
use iced::Element;
fn map(message: Local) -> Message { match message {
        Local::DialogueFlowExpandEditToolSectionToggled(a) => Message::Settings(Box::new(SettingsMessage::DialogueFlowExpandEditToolSectionToggled(a))),
        Local::DialogueFlowExpandShellToolSectionToggled(a) => Message::Settings(Box::new(SettingsMessage::DialogueFlowExpandShellToolSectionToggled(a))),
        Local::DialogueFlowShowReasoningSummaryToggled(a) => Message::Settings(Box::new(SettingsMessage::DialogueFlowShowReasoningSummaryToggled(a))),
Local::None => Message::None, Local::CopyCode(value) => Message::CopyCode(value), Local::OpenUrlExternal(value) => Message::View(Box::new(crate::app::message::ViewMessage::OpenUrlExternal(value))), Local::AppendText(value) => Message::Chat(Box::new(crate::app::message::ChatMessage::AppendText(value))),
}}
fn inputs(app: &App) -> View<'_> {
    let settings = &app.general_settings;
    View {
        dialogue_flow_show_reasoning_summary: settings.dialogue_flow_show_reasoning_summary,
        dialogue_flow_expand_shell_tool_section: settings.dialogue_flow_expand_shell_tool_section,
        dialogue_flow_expand_edit_tool_section: settings.dialogue_flow_expand_edit_tool_section,
        dialogue_flow_settings_save_message: &settings.dialogue_flow_settings_save_message,
        dialogue_flow_settings_translation: &settings.dialogue_flow_settings_translation,
        desktop_locale: settings.desktop_locale,
        app_theme: &app.appearance.app_theme,
        help_text: |i18n, theme, title, body| {
            crate::app::components::chat_panel::message_view::selectable_titled_text(
                title,
                body,
                theme.map(|theme| theme.palette().text),
                i18n,
            )
            .map(|message| match message {
                Message::CopyCode(text) => Local::CopyCode(text),
                Message::View(view) => match *view {
                    crate::app::message::ViewMessage::OpenUrlExternal(url) => {
                        Local::OpenUrlExternal(url)
                    }
                    _ => Local::None,
                },
                Message::Chat(chat) => match *chat {
                    crate::app::message::ChatMessage::AppendText(text) => Local::AppendText(text),
                    _ => Local::None,
                },
                _ => Local::None,
            })
        },
    }
}
pub fn view(app: &App) -> Element<'_, Message> { desktop_settings_agents::system_settings_dialogue_flow::view(&inputs(app)).map(map) }

#[cfg(test)]
#[path = "system_settings_dialogue_flow_ui_refresh_29_tests.rs"]
mod system_settings_dialogue_flow_ui_refresh_29_tests;

#[cfg(test)]
#[path = "settings_help_routing_tests.rs"]
mod routing_tests;
