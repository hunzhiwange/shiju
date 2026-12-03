use crate::app::{App, Message};
use desktop_editor::components::markdown_editor::{MarkdownFormat, parse_preview};
use desktop_task_board::detail::{
    FORM_PROMPT_EDITOR_ID, PROMPT_IMAGE_ATTACHMENT_PREFIX, PromptEditorEvent, PromptToolbarMenu,
};
use iced::Task;
use iced::widget::operation;

pub(super) fn update(app: &mut App, event: PromptEditorEvent) -> Task<Message> {
    let board = &mut app.task_board;
    let creating = board.task_board_create_modal_open;
    if creating {
        if board.create.submitting || board.task_board_is_import_mode {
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
        PromptEditorEvent::Preview(preview) => {
            form.toolbar_menu = None;
            form.preview = preview.then(|| parse_preview(&body.text()));
            return if !preview {
                operation::focus(FORM_PROMPT_EDITOR_ID)
            } else if creating {
                Task::none()
            } else {
                super::detail_update::refresh_prompt_images(app)
            };
        }
        _ if form.preview.is_some() => return Task::none(),
        PromptEditorEvent::Edit(action) => {
            let changed = action.is_edit();
            body.perform(action);
            if changed {
                board.task_board_draft.prompt = body.text();
            }
        }
        PromptEditorEvent::EditTextColor(color) => {
            if form.toolbar_menu == Some(PromptToolbarMenu::TextColor) {
                form.text_color = Some(color);
            }
        }
        PromptEditorEvent::Format(format) => {
            format.apply(body);
            board.task_board_draft.prompt = body.text();
            form.toolbar_menu = None;
            return operation::focus(FORM_PROMPT_EDITOR_ID);
        }
        PromptEditorEvent::SetMenu(menu) => {
            form.toolbar_menu = menu;
            if menu.is_none() {
                return operation::focus(FORM_PROMPT_EDITOR_ID);
            }
        }
        PromptEditorEvent::InsertImage(id) => {
            if creating
                || board.task_board_editing_task_id.as_ref() != Some(&board.detail.task_id)
                || app.navigation_tabs.project_path.as_deref()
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
            board.task_board_draft.prompt = body.text();
            form.toolbar_menu = None;
            return operation::focus(FORM_PROMPT_EDITOR_ID);
        }
    }
    Task::none()
}
