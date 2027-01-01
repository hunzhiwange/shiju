use super::next_agent_scheduler_status_generation;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_editor::components::markdown_editor::{MarkdownFormat, parse_preview, perform_markdown_action};
use desktop_task_board::detail::{
    AttachmentPasteTarget, Event as DetailEvent, FORM_PROMPT_EDITOR_ID,
    PROMPT_IMAGE_ATTACHMENT_PREFIX, PromptContextMenu, PromptContextMenuEvent, PromptEditorEvent,
    PromptToolbarMenu,
};
use desktop_ui_controls::text_editor_context_menu::{
    EditHistory, SelectionActionOutcome, close_menu, focus_editor_task, open_menu, paste_action,
    paste_task, selection_copy_task, selection_cut_task, selection_delete_task,
};
use iced::Task;
use iced::widget::{operation, text_editor};

pub(super) fn update(app: &mut App, event: PromptEditorEvent) -> Task<Message> {
    let board = &mut app.task_board;
    let creating = board.task_board_create_modal_open;
    if creating {
        if board.create.submitting
            || board.task_board_is_import_mode
            || board.create.ai.as_ref().is_some_and(|ai| {
                ai.model.open
                    || ai.references.picker.is_some()
                    || ai.generation.is_some()
                    || ai.preview.is_some()
            })
        {
            return Task::none();
        }
    } else if board.detail.write_pending()
        || !board.task_board_viewing_logs.as_ref().is_some_and(|task| {
            board.task_board_editing_task_id.as_ref() == Some(&task.id)
                && !task.archived
                && !task.deleted
        })
    {
        return Task::none();
    }

    let form = &mut board.form_prompt;
    let body = &mut board.task_board_prompt_editor;
    match event {
        PromptEditorEvent::ToggleTask(toggle) => {
            let before = form.history.snapshot(body);
            if form.preview.is_some()
                && let Some(document) = toggle.apply_to_draft(body)
            {
                form.history.record(before, body);
                form.preview = Some(document);
                board.task_board_draft.prompt = body.text();
            }
        }
        PromptEditorEvent::Preview(preview) => {
            form.toolbar_menu = None;
            form.context_menu = PromptContextMenu::default();
            form.preview = preview.then(|| parse_preview(&body.text()));
            return if !preview {
                operation::focus(FORM_PROMPT_EDITOR_ID)
            } else if creating {
                super::creation::attachments::refresh_draft_prompt_images(app)
            } else {
                super::detail_update::refresh_prompt_images(app)
            };
        }
        PromptEditorEvent::SetMenu(menu) => {
            close_menu(&mut form.context_menu.menu);
            if set_menu(&mut form.toolbar_menu, menu, body) && form.preview.is_none() {
                return operation::focus(FORM_PROMPT_EDITOR_ID);
            }
        }
        _ if form.preview.is_some() => return Task::none(),
        PromptEditorEvent::ContextMenu(event) => {
            if matches!(&event, PromptContextMenuEvent::Open(_)) {
                form.toolbar_menu = None;
            }
            if matches!(&event, PromptContextMenuEvent::Paste) && form.context_menu.menu.open {
                close_menu(&mut form.context_menu.menu);
                return if creating {
                    super::creation::update(app, desktop_task_board::creation::Event::Paste)
                } else {
                    super::detail_update::update(
                        app,
                        DetailEvent::PasteIntoTarget(AttachmentPasteTarget::FormPrompt),
                    )
                };
            }
            let (changed, task) = update_context_menu(
                &mut form.context_menu,
                &mut form.history,
                body,
                FORM_PROMPT_EDITOR_ID,
                event,
                |event| TaskBoardMessage::FormPrompt(PromptEditorEvent::ContextMenu(event)).into(),
            );
            if changed {
                board.task_board_draft.prompt = body.text();
            }
            return task;
        }
        PromptEditorEvent::Edit(action) => {
            if matches!(form.toolbar_menu, Some(PromptToolbarMenu::Selection(_))) {
                form.toolbar_menu = None;
            }
            if edit(&mut form.history, body, action) {
                board.task_board_draft.prompt = body.text();
            }
        }
        PromptEditorEvent::EditTextColor(color) => {
            if form.toolbar_menu == Some(PromptToolbarMenu::TextColor) {
                form.text_color = Some(color);
            }
        }
        PromptEditorEvent::Format(format) => {
            let before = form.history.snapshot(body);
            format.apply(body);
            form.history.record(before, body);
            board.task_board_draft.prompt = body.text();
            form.toolbar_menu = None;
            return operation::focus(FORM_PROMPT_EDITOR_ID);
        }
        PromptEditorEvent::InsertImage(id) => {
            let before = form.history.snapshot(body);
            if creating {
                let Some(attachment) =
                    board.create.attachments.iter().find(|attachment| attachment.id == id)
                else {
                    return Task::none();
                };
                let url = format!("{PROMPT_IMAGE_ATTACHMENT_PREFIX}{}", attachment.id);
                MarkdownFormat::insert_image(body, &attachment.name, &url);
                form.history.record(before, body);
                board.task_board_draft.prompt = body.text();
                form.toolbar_menu = None;
                return operation::focus(FORM_PROMPT_EDITOR_ID);
            }
            if board.task_board_editing_task_id.as_ref() != Some(&board.detail.task_id)
                || app.resource_tabs.boards.project(&app.navigation_tabs).as_deref()
                    != Some(board.detail.project.as_str())
            {
                return Task::none();
            }
            let Some(attachment) =
                board.detail.data.as_ref().and_then(|data| {
                    data.attachments.iter().find(|attachment| attachment.id == id)
                })
            else {
                return Task::none();
            };
            let url = format!("{PROMPT_IMAGE_ATTACHMENT_PREFIX}{}", attachment.id);
            MarkdownFormat::insert_image(body, &attachment.name, &url);
            form.history.record(before, body);
            board.task_board_draft.prompt = body.text();
            form.toolbar_menu = None;
            return operation::focus(FORM_PROMPT_EDITOR_ID);
        }
    }
    Task::none()
}

// Check the selection after all queued drag actions have reached the editor.
// Closing a passive selection bar must leave focus with the clicked control.
pub(super) fn set_menu(
    current: &mut Option<PromptToolbarMenu>,
    menu: Option<PromptToolbarMenu>,
    body: &text_editor::Content,
) -> bool {
    let refocus = menu.is_none() && !matches!(current, Some(PromptToolbarMenu::Selection(_)));
    *current = menu.filter(|item| {
        if matches!(item, PromptToolbarMenu::Selection(_)) {
            let cursor = body.cursor();
            cursor.selection.is_some_and(|end| end != cursor.position)
        } else {
            true
        }
    });
    refocus
}

pub(super) fn edit(
    history: &mut EditHistory,
    body: &mut text_editor::Content,
    action: text_editor::Action,
) -> bool {
    let before = action.is_edit().then(|| history.snapshot(body));
    perform_markdown_action(body, action);
    if let Some(before) = before {
        history.record(before, body);
        return true;
    }
    false
}

pub(super) fn update_context_menu(
    state: &mut PromptContextMenu,
    history: &mut EditHistory,
    body: &mut text_editor::Content,
    id: &'static str,
    event: PromptContextMenuEvent,
    send: impl Fn(PromptContextMenuEvent) -> Message + Send + 'static,
) -> (bool, Task<Message>) {
    use PromptContextMenuEvent::*;

    let editor_id = id.into();
    match event {
        Undo | Redo => {
            close_menu(&mut state.menu);
            let changed =
                if matches!(event, Redo) { history.redo(body) } else { history.undo(body) };
            return (changed, focus_editor_task(&editor_id));
        }
        Open(point) => {
            open_menu(&mut state.menu, point);
            return (false, focus_editor_task(&editor_id));
        }
        Pasted { request, text } => {
            if state.pending_paste != Some(request) {
                return (false, Task::none());
            }
            state.pending_paste = None;
            if text.is_empty() {
                return (false, Task::none());
            }
            edit(history, body, paste_action(text));
            return (true, Task::none());
        }
        _ if !state.menu.open => return (false, Task::none()),
        _ => close_menu(&mut state.menu),
    }

    let before = matches!(event, Cut | Delete).then(|| history.snapshot(body));
    let (outcome, task) = match event {
        Copy => selection_copy_task(body, &editor_id),
        Cut => selection_cut_task(body, &editor_id),
        Delete => selection_delete_task(body, &editor_id),
        Paste => {
            let request = next_agent_scheduler_status_generation();
            state.pending_paste = Some(request);
            return (false, paste_task(&editor_id, move |text| send(Pasted { request, text })));
        }
        _ => return (false, Task::none()),
    };
    if let Some(before) = before {
        history.record(before, body);
    }
    (matches!(outcome, SelectionActionOutcome::Cut | SelectionActionOutcome::Deleted), task)
}
