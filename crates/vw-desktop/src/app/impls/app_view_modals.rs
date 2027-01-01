use super::message;
use super::{App, Message};

pub(crate) use crate::app::components::system_settings_companion::size_modal::with_size_modal;

mod account_details;
mod chat_fork;
mod chat_reset;
mod create_project;
mod custom_section;
mod file_tree_delete;
mod git_diff;
mod permission_modal;
mod project_edit;
mod question_modal;
mod recent_project_remove;
mod rename;

pub(crate) use account_details::with_account_details;
pub(crate) use chat_fork::with_chat_fork_dialog;
pub(crate) use chat_reset::with_chat_reset_dialog;
pub(crate) use create_project::with_create_project_modal;
pub(crate) use custom_section::with_custom_section_modal;
pub(crate) use file_tree_delete::with_file_tree_delete_confirm;
pub(crate) use git_diff::with_git_diff_overlays;
pub(crate) use permission_modal::with_permission_modal;
pub(crate) use project_edit::with_project_edit;
pub(crate) use question_modal::with_question_modal;
pub(crate) use recent_project_remove::with_recent_project_remove_confirm;
pub(crate) use rename::with_session_rename;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use crate::app::components::voice_chat::with_voice_chat;

pub(crate) fn with_knowledge_source<'a>(
    app: &'a App,
    root: iced::Element<'a, Message>,
) -> iced::Element<'a, Message> {
    use desktop_session::knowledge::{Action, Operation};

    let Some((context, target, content)) = app.session_state.knowledge_answers.preview.as_ref()
    else {
        return root;
    };
    if message::chat::stream::changes::context(app).as_ref() != Some(context) {
        return root;
    }
    let close = Message::Chat(Box::new(message::ChatMessage::KnowledgeDisplay(Action(
        context.clone(),
        Operation::Close,
    ))));
    desktop_chat_view::message_view::knowledge_sources::with_preview(
        root,
        desktop_i18n::I18n::new(app.general_settings.desktop_locale),
        &target.source,
        content.as_deref(),
        close,
    )
}
