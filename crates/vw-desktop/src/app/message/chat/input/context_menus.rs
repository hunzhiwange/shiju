use super::shared::{close_input_context_menu, focus_input_editor};
use super::ClipboardPastePayload;
use crate::app::components::chat_panel::tool_text_support::selected_chat_text_for_target;
use crate::app::components::text_editor_context_menu::TextContextAction;
use crate::app::message::chat::input::clipboard::read_clipboard_for_input;
use crate::app::message::project::helpers::append_local_attachments;
use crate::app::{App, Message};
use iced::{Task, widget::text_editor};

pub(super) fn handle_open_input_context_menu(app: &mut App, x: f32, y: f32) -> Task<Message> {
    app.session_state.input_context_menu.open(x, y);
    Task::none()
}

pub(super) fn handle_close_input_context_menu(app: &mut App) -> Task<Message> {
    close_input_context_menu(app);
    Task::none()
}

pub(super) fn handle_copy_input_selection(app: &mut App) -> Task<Message> {
    apply_input_menu(app, desktop_chat_input::input_panel::input_menu::Action::Copy)
}

pub(super) fn handle_cut_input_selection(app: &mut App) -> Task<Message> {
    apply_input_menu(app, desktop_chat_input::input_panel::input_menu::Action::Cut)
}

pub(super) fn handle_paste_into_input(app: &mut App) -> Task<Message> {
    close_input_context_menu(app);
    read_clipboard_for_input()
}

pub(super) fn handle_clipboard_paste_resolved(
    app: &mut App,
    payload: ClipboardPastePayload,
) -> Task<Message> {
    match payload {
        ClipboardPastePayload::Text(content) => super::file_search::paste_clipboard(app, content),
        ClipboardPastePayload::AttachmentPath(path) => {
            append_local_attachments(app, vec![path]);
            focus_input_editor(app)
        }
        ClipboardPastePayload::Empty => focus_input_editor(app),
        ClipboardPastePayload::LocalizedError { source, arguments } => {
            app.show_localized_toast(crate::app::state::ToastKind::Error, source, arguments)
        }
        ClipboardPastePayload::Error(error) => {
            app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "粘贴失败：%s",
                vec![error.into()],
            )
        }
    }
}

pub(super) fn handle_select_all_input(app: &mut App) -> Task<Message> {
    apply_input_menu(app, desktop_chat_input::input_panel::input_menu::Action::SelectAll)
}

pub(super) fn handle_open_message_context_menu(
    app: &mut App,
    target: u64,
    x: f32,
    y: f32,
    text: String,
) -> Task<Message> {
    app.session_state.chat_context_menu.target = Some(target);
    app.session_state.chat_context_menu.position = Some((x, y));
    let text = selected_chat_text_for_target(app, target).unwrap_or(text);
    app.session_state.chat_context_menu.open(target, x, y, text);
    Task::none()
}

pub(super) fn handle_close_message_context_menu(app: &mut App) -> Task<Message> {
    app.session_state.chat_context_menu.close();
    Task::none()
}

pub(super) fn handle_copy_context_menu_text(app: &mut App) -> Task<Message> {
    handle_text_context_action(app, TextContextAction::Copy)
}

pub(super) fn handle_append_context_menu_text(app: &mut App) -> Task<Message> {
    handle_text_context_action(app, TextContextAction::Append)
}

pub(super) fn handle_add_context_menu_text_to_memos(app: &mut App) -> Task<Message> {
    let text = app.session_state.chat_context_menu.take_text();
    crate::app::resource_tabs::memos::quick_add(app, text)
}

pub(super) fn handle_add_context_menu_text_to_stickies(app: &mut App) -> Task<Message> {
    let text = app.session_state.chat_context_menu.take_text();
    crate::app::resource_tabs::stickies::quick_add(app, text)
}

pub(super) fn handle_search_context_menu_with_baidu(app: &mut App) -> Task<Message> {
    handle_text_context_action(app, TextContextAction::Baidu)
}

pub(super) fn handle_search_context_menu_with_google(app: &mut App) -> Task<Message> {
    handle_text_context_action(app, TextContextAction::Google)
}

pub(super) fn handle_search_context_menu_with_bing(app: &mut App) -> Task<Message> {
    handle_text_context_action(app, TextContextAction::Bing)
}

fn handle_text_context_action(app: &mut App, action: TextContextAction) -> Task<Message> {
    action
        .dispatch(app.session_state.chat_context_menu.take_text())
        .map(crate::app::components::text_editor_context_menu::text_context_message)
        .map_or_else(Task::none, Task::done)
}

pub(super) fn handle_open_fork_session_dialog(
    app: &mut App,
    anchor: Option<crate::app::message::chat::ForkSessionAnchor>,
) -> Task<Message> {
    if app.session_state.chat_fork_dialog.as_ref().is_some_and(|dialog| dialog.in_progress) {
        return Task::none();
    }
    app.session_state.chat_reset_menu_idx = None;
    app.session_state.chat_fork_dialog = anchor.filter(|anchor| crate::app::message::chat::fork_session_anchor_is_current(&anchor, app)).and_then(|anchor| {
        let index = app.chat_view.chat_message_ids
            .iter()
            .position(|id| id.as_deref() == Some(anchor.user_message_id.as_str()))?;
        let prompt = crate::app::components::chat_panel::message_view::chat_message_action_text(
            app, index, false,
        )?;
        Some(crate::app::message::chat::ForkSessionDialog { anchor, prompt, in_progress: false })
    });
    if app.session_state.chat_fork_dialog.is_some() {
        Task::none()
    } else {
        app.show_localized_toast(
            crate::app::state::ToastKind::Warning,
            "无法确认此消息的轮次，请重新打开源会话后再试",
            vec![],
        )
    }
}

pub(super) fn handle_close_fork_session_dialog(app: &mut App) -> Task<Message> {
    desktop_session::message::chat::fork::close_fork_dialog(&mut app.session_state.chat_fork_dialog);
    Task::none()
}

pub(super) fn handle_toggle_reset_menu(app: &mut App, msg_idx: usize) -> Task<Message> {
    desktop_session::message::chat::fork::toggle_reset_menu(
        &mut app.session_state.chat_fork_dialog, &mut app.session_state.chat_reset_menu_idx, msg_idx,
    );
    Task::none()
}

pub(super) fn handle_close_reset_menu(app: &mut App) -> Task<Message> {
    app.session_state.chat_reset_menu_idx = None;
    Task::none()
}
#[cfg(test)]
#[path = "context_menus_tests.rs"]
mod context_menus_tests;

fn apply_input_menu(
    app: &mut App,
    action: desktop_chat_input::input_panel::input_menu::Action,
) -> Task<Message> {
    use desktop_chat_input::input_panel::input_menu::{self, Action};
    app.session_state.input_context_menu.close();
    if matches!(action, Action::SelectAll) {
        let select =
            super::file_search::handle_input_editor_action(app, text_editor::Action::SelectAll);
        return Task::batch([select, focus_input_editor(app)]);
    }
    let runtime = app.current_session_runtime_mut();
    runtime.sync_context_positions();
    let text = input_menu::marked_selection(&runtime.input_editor, &runtime.tool_selector);
    if text.is_empty() {
        return Task::none();
    }
    let copy = Task::done(Message::CopyCode(text));
    if matches!(action, Action::Cut) {
        let cut = super::file_search::handle_input_editor_action(
            app,
            text_editor::Action::Edit(text_editor::Edit::Backspace),
        );
        Task::batch([copy, cut])
    } else {
        copy
    }
}
