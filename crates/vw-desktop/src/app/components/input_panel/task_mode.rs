use crate::app::{App, Message, message};
use vw_api_chat_identity::ReasoningEffortDto;
use iced::Element;
use desktop_chat_input::input_panel::task_mode as domain;
fn map_message(value: domain::Message) -> Message {
 use domain::Message as Local;
 match value {
 Local::None => Message::None,
 Local::Copy(text) => Message::CopyCode(text),
 Local::Append(text) => crate::app::components::text_editor_context_menu::text_context_message(desktop_ui_controls::text_editor_context_menu::TextContextEffect::Append(text)),
 Local::OpenUrl(url) => crate::app::components::text_editor_context_menu::text_context_message(desktop_ui_controls::text_editor_context_menu::TextContextEffect::OpenUrl(url)),
 Local::Selection { session_id, message_idx, text_idx, text } => Message::ChatMarkdownSelectionChanged { session_id: Box::new(session_id), message_idx, text_idx, text: text.map(Box::new) },
 Local::PriorityChanged(v) => Message::Chat(Box::new(message::ChatMessage::TaskModePriorityChanged(v))),
 Local::Picker(action) => Message::TaskBoard(Box::new(desktop_task_board::message::TaskBoardMessage::TaskModePicker(domain::PickerEvent::Action(action)))),
 Local::ExecutorChanged(v) => Message::Chat(Box::new(message::ChatMessage::TaskModeExecutorChanged(v))),
 Local::SearchAgents(query) => Message::TaskBoard(Box::new(desktop_task_board::message::TaskBoardMessage::TaskModePicker(domain::PickerEvent::SearchAgents(query)))),
}
}
pub fn task_mode_form<'a>(
    app: &'a App,
    pane: super::ComposerPane<'a>,
    task_mode_enabled: bool,
    task_mode_priority: &str,
    task_mode_model: &str,
    task_mode_executor: Option<String>,
    task_mode_reasoning_effort: Option<ReasoningEffortDto>,
) -> Element<'a, Message> {
domain::task_mode_form(domain::Input {
 picker: pane.runtime.map(|runtime| &runtime.task_picker),
 i18n: crate::app::i18n::I18n::new(app.general_settings.desktop_locale), theme: &app.appearance.app_theme,
 default_model: app.chat_default_model(), providers: &app.model_settings.providers, agents: &app.session_state.acp_agents,
}, task_mode_enabled, task_mode_priority,
 task_mode_model,  task_mode_executor, task_mode_reasoning_effort).map(map_message)
}
