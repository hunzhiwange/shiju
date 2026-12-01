//! 会话状态借用投影与详情动作映射。
use crate::app::{App, Message, message::ChatMessage};
use desktop_chat_tools::tools::{
    detail_input::{DetailInput, DialogInput, Message as Local},
    tool_detail_dialog as domain,
};
use desktop_session::message::chat::input::tool_detail::ToolDetailCopy;

fn input(app: &App) -> DetailInput<'_> {
    let dialog = app.chat_interaction.tool_detail_dialog.as_ref().map(|dialog| DialogInput {
        title: &dialog.title,
        has_command: dialog.command.is_some(),
        copy_pending: matches!(dialog.copy, ToolDetailCopy::Pending(..)),
        copied: match &dialog.copy {
            ToolDetailCopy::Copied(_, kind) => Some(*kind),
            _ => None,
        },
        editor: &dialog.editor,
        editor_id: &dialog.editor_id,
        scroll_top_line: dialog.scroll_top_line,
        context_menu_open: dialog.context_menu_open,
        context_menu_pos: dialog.context_menu_pos,
    });
    DetailInput {
        dialog,
        i18n: crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        line_height: app.preview_state.current_line_height,
    }
}
fn map(message: Local) -> Message {
 Message::Chat(match message {
 Local::CloseToolDetail => ChatMessage::CloseToolDetail,
 Local::CopyToolDetail(kind) => ChatMessage::CopyToolDetail(kind),
 Local::ToolDetailEditorAction(action) => ChatMessage::ToolDetailEditorAction(action),
 Local::ToolDetailEditorWheelScrolled {delta, viewport_height} => ChatMessage::ToolDetailEditorWheelScrolled {delta, viewport_height},
 Local::ToolDetailScrollbarChanged {top_line, viewport_height} => ChatMessage::ToolDetailScrollbarChanged {top_line, viewport_height},
 Local::ToolDetailOpenContextMenu {x,y} => ChatMessage::ToolDetailOpenContextMenu {x,y},
 Local::ToolDetailUndo => ChatMessage::ToolDetailUndo,
 Local::ToolDetailRedo => ChatMessage::ToolDetailRedo,
 Local::ToolDetailCloseContextMenu => ChatMessage::ToolDetailCloseContextMenu,
 Local::ToolDetailContextMenuCopy => ChatMessage::ToolDetailContextMenuCopy,
 Local::ToolDetailContextMenuCut => ChatMessage::ToolDetailContextMenuCut,
 Local::ToolDetailContextMenuPaste => ChatMessage::ToolDetailContextMenuPaste,
 Local::ToolDetailContextMenuDelete => ChatMessage::ToolDetailContextMenuDelete,
 })
}
pub fn tool_detail_dialog_view(app: &App) -> Option<iced::Element<'_, Message>> {
 domain::tool_detail_dialog_view(input(app)).map(|v| v.map(map))
}
