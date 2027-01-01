use crate::app::components::chat_panel::tools::{
    is_mcp_tool_raw,
    workflow_node_detail_body,
};
use crate::app::{App, Message};
use super::ChatMessage;
use desktop_chat_tools::tools::detail_input::CopyKind;
use desktop_session::message::chat::input::tool_detail::{self as domain, ToolDetailCopy};
use iced::{
    Task, mouse,
    widget::{Id, text_editor},
};

pub(super) fn handle_copy_tool_detail(app: &mut App, kind: CopyKind) -> Task<Message> {
    let Some(dialog) = app.chat_interaction.tool_detail_dialog.as_mut() else {
        return Task::none();
    };
    if matches!(dialog.copy, ToolDetailCopy::Pending(..)) {
        return Task::none();
    }

    let text = match kind {
        CopyKind::Command => {
            let Some(command) = &dialog.command else {
                return Task::none();
            };
            command.clone()
        }
        CopyKind::Result => dialog.editor.text(),
    };
    let request = Id::unique();
    dialog.copy = ToolDetailCopy::Pending(request.clone(), kind);

    #[cfg(not(target_arch = "wasm32"))]
    let write = crate::app::message::write_native_clipboard(text).map(|result| result.is_ok());
    #[cfg(target_arch = "wasm32")]
    let write = iced::clipboard::write(text).chain(Task::done(true));

    write.map(move |succeeded| {
        Message::Chat(Box::new(ChatMessage::ToolDetailCopyFinished(request.clone(), succeeded)))
    })
}

pub(super) fn handle_tool_detail_copy_finished(
    app: &mut App,
    request: Id,
    succeeded: bool,
) -> Task<Message> {
    let Some(dialog) = app.chat_interaction.tool_detail_dialog.as_mut() else {
        return Task::none();
    };
    let ToolDetailCopy::Pending(pending, kind) = &dialog.copy else {
        return Task::none();
    };
    if pending != &request {
        return Task::none();
    }

    if succeeded {
        dialog.copy = ToolDetailCopy::Copied(request.clone(), *kind);
        crate::app::message::after(
            std::time::Duration::from_secs(2),
            Message::Chat(Box::new(ChatMessage::ToolDetailCopyExpired(request))),
        )
    } else {
        dialog.copy = ToolDetailCopy::Idle;
        app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            "复制失败：系统剪贴板不可用或访问被拒绝",
            vec![],
        )
    }
}

pub(super) fn handle_tool_detail_copy_expired(app: &mut App, request: Id) -> Task<Message> {
    if let Some(dialog) = app.chat_interaction.tool_detail_dialog.as_mut()
        && matches!(&dialog.copy, ToolDetailCopy::Copied(copied, _) if copied == &request)
    {
        dialog.copy = ToolDetailCopy::Idle;
    }
    Task::none()
}

pub(crate) fn handle_open_tool_detail(
    app: &mut App,
    msg_idx: usize,
    tool_idx: usize,
    raw: String,
    panel: Option<Id>,
) -> Task<Message> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let Some(detail) = tool_detail_from_raw(i18n, &raw) else { return Task::none() };
    let mut state = domain::ToolDetailState {
        tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(),
        current_line_height: app.preview_state.current_line_height,
    };
    let task = domain::handle_open_tool_detail(&mut state, msg_idx, tool_idx, Some(detail));
    if let Some(dialog) = &mut state.tool_detail_dialog {
        dialog.panel = panel;
    }
    app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
    task.map(|message| match message {
        domain::ToolDetailMessage::EditorAction(action) => {
            Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action)))
        }
    })
}

pub(super) fn handle_tool_detail_editor_action(
    app: &mut App,
    action: text_editor::Action,
) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_tool_detail_editor_action(&mut state , action);
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
pub(super) fn handle_tool_detail_undo(app: &mut App) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_tool_detail_undo(&mut state );
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
pub(super) fn handle_tool_detail_redo(app: &mut App) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_tool_detail_redo(&mut state );
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
pub(super) fn handle_tool_detail_open_context_menu(app: &mut App, x: f32, y: f32) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_tool_detail_open_context_menu(&mut state , x, y);
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
pub(super) fn handle_tool_detail_close_context_menu(app: &mut App) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_tool_detail_close_context_menu(&mut state );
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
pub(super) fn handle_tool_detail_context_menu_copy(app: &mut App) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_tool_detail_context_menu_copy(&mut state );
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
pub(super) fn handle_tool_detail_context_menu_cut(app: &mut App) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_tool_detail_context_menu_cut(&mut state );
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
pub(super) fn handle_tool_detail_context_menu_paste(app: &mut App) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_tool_detail_context_menu_paste(&mut state );
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
pub(super) fn handle_tool_detail_context_menu_delete(app: &mut App) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_tool_detail_context_menu_delete(&mut state );
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
pub(super) fn handle_tool_detail_editor_wheel_scrolled(
    app: &mut App,
    delta: mouse::ScrollDelta,
    viewport_height: f32,
) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_tool_detail_editor_wheel_scrolled(&mut state , delta, viewport_height);
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
pub(super) fn handle_tool_detail_scrollbar_changed(
    app: &mut App,
    top_line: f32,
    viewport_height: f32,
) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_tool_detail_scrollbar_changed(&mut state , top_line, viewport_height);
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
pub(super) fn handle_close_tool_detail(app: &mut App) -> Task<Message> {
 let mut state = domain::ToolDetailState { tool_detail_dialog: app.chat_interaction.tool_detail_dialog.take(), current_line_height: app.preview_state.current_line_height };
 let task = domain::handle_close_tool_detail(&mut state );
 app.chat_interaction.tool_detail_dialog = state.tool_detail_dialog;
 task.map(|message| match message { domain::ToolDetailMessage::EditorAction(action) => Message::Chat(Box::new(ChatMessage::ToolDetailEditorAction(action))) })
}
fn tool_detail_from_raw(i18n: crate::app::i18n::I18n, raw: &str) -> Option<domain::ToolDetail> {
 domain::tool_detail_from_raw(i18n, raw, is_mcp_tool_raw(raw), workflow_node_detail_body)
}
