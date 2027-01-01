use crate::app::{App, Message};
use desktop_expert_hub::views::knowledge_workspace::{self as workspace, ViewInput};
pub fn view(app: &App) -> iced::Element<'_, Message> {
    workspace::view(ViewInput {
        knowledge: &app.knowledge, desktop_locale: app.general_settings.desktop_locale, app_theme: &app.appearance.app_theme,
        files_dragging: !app.file_tree_interaction.dragging_file_paths.is_empty()
            || !app.file_tree_interaction.pending_drop_file_paths.is_empty(),
        last_copied_code_hash: app.clipboard_state.last_copied_code_hash,
    }).map(|message| match message {
        workspace::Message::Knowledge(value) => Message::Knowledge(Box::new(value)),
        workspace::Message::OpenMultimodalSettings => Message::View(Box::new(
            crate::app::message::ViewMessage::OpenSystemSettingsTarget(
                crate::app::components::system_settings_search::SystemSettingsSearchTarget::Models(
                    crate::app::state::ModelConfigTab::Multimodal,
                ),
            ),
        )),
        workspace::Message::CopyCode(value) => Message::CopyCode(value),
        workspace::Message::AppendToInput(value) => crate::app::components::text_editor_context_menu::text_context_message(desktop_ui_controls::text_editor_context_menu::TextContextEffect::Append(value)),
        workspace::Message::View(workspace::ViewMessage::OpenUrlExternal(url)) => Message::View(Box::new(crate::app::message::ViewMessage::OpenUrlExternal(url))),
        workspace::Message::None => Message::None,
        workspace::Message::Selection { session_id, message_idx, text_idx, text } => Message::ChatMarkdownSelectionChanged { session_id: Box::new(session_id), message_idx, text_idx, text: text.map(Box::new) },
    })
}
