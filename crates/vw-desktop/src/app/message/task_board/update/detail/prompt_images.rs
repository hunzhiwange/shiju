use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_editor::components::markdown_editor::PreviewDocument;
use desktop_task_board::detail::{Event, PROMPT_IMAGE_ATTACHMENT_PREFIX, PromptImage, State};
use iced::Task;
use iced::widget::image;
use vw_api_agent_scheduler::AgentSchedulerTaskAttachmentDto;

use super::{attachments, next_agent_scheduler_status_generation};

pub(super) fn refresh(app: &mut App) -> Task<Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let Some((state, form_preview)) = current_detail(app) else {
        return Task::none();
    };
    let Some(data) = &state.data else {
        return Task::none();
    };
    state.prompt_images.retain(|id, _| data.attachments.iter().any(|file| file.id == *id));

    let ids = image_ids(state, form_preview).map(str::to_owned).collect::<Vec<_>>();
    Task::batch(ids.into_iter().map(|id| load(state, id, false, i18n)))
}

pub(super) fn retry(app: &mut App, id: String) -> Task<Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let Some((state, form_preview)) = current_detail(app) else {
        return Task::none();
    };
    if !image_ids(state, form_preview).any(|image_id| image_id == id.as_str()) {
        return Task::none();
    }
    if state.data.is_some() && attachment(state, &id).is_none() {
        return app.show_error_toast(i18n.__("无法预览附件").to_owned());
    }
    if matches!(state.prompt_images.get(&id), Some(PromptImage::Ready(_))) {
        return super::update_event(app, Event::OpenTaskAttachment { id, preview: true });
    }
    load(state, id, true, i18n)
}

pub(super) fn loaded(
    app: &mut App,
    id: String,
    request: u64,
    report_error: bool,
    result: Result<image::Handle, String>,
) -> Task<Message> {
    let Some((state, _)) = current_detail(app) else {
        return Task::none();
    };
    if !matches!(state.prompt_images.get(&id), Some(PromptImage::Loading(pending)) if *pending == request)
    {
        return Task::none();
    }
    if attachment(state, &id).is_none() {
        state.prompt_images.remove(&id);
        return Task::none();
    }
    match result {
        Ok(handle) => {
            state.prompt_images.insert(id, PromptImage::Ready(handle));
        }
        Err(error) => {
            state.prompt_images.insert(id, PromptImage::Failed);
            if report_error {
                return app.show_error_toast(error);
            }
        }
    }
    Task::none()
}

fn current_detail(app: &mut App) -> Option<(&mut State, Option<&PreviewDocument>)> {
    let board = &mut app.task_board;
    let task = board.task_board_viewing_logs.as_ref()?;
    let form_preview = board.form_prompt.preview.as_ref().filter(|_| {
        !board.task_board_create_modal_open
            && board.task_board_editing_task_id.as_ref() == Some(&task.id)
    });
    let state = &mut board.detail;
    (task.id == state.task_id
        && app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() == Some(state.project.as_str()))
    .then_some((state, form_preview))
}

fn image_ids<'a>(
    state: &'a State,
    form_preview: Option<&'a PreviewDocument>,
) -> impl Iterator<Item = &'a str> {
    let document = state
        .prompt_draft
        .as_ref()
        .and_then(|draft| draft.preview.as_ref())
        .unwrap_or(&state.prompt_markdown.document);
    std::iter::once(document)
        .chain(form_preview)
        .flat_map(PreviewDocument::image_urls)
        .filter_map(|url| url.strip_prefix(PROMPT_IMAGE_ATTACHMENT_PREFIX))
}

fn attachment<'a>(state: &'a State, id: &str) -> Option<&'a AgentSchedulerTaskAttachmentDto> {
    state.data.as_ref()?.attachments.iter().find(|item| item.id == id)
}

fn load(state: &mut State, id: String, report_error: bool, i18n: I18n) -> Task<Message> {
    if state
        .prompt_images
        .get(&id)
        .is_some_and(|image| !report_error || !matches!(image, PromptImage::Failed))
    {
        return Task::none();
    }
    let Some(file) = attachment(state, &id).cloned() else {
        return Task::none();
    };
    let request = next_agent_scheduler_status_generation();
    state.prompt_images.insert(id.clone(), PromptImage::Loading(request));
    Task::perform(
        attachments::inline_image(state.project.clone(), state.task_id.clone(), file, i18n),
        move |result| {
            TaskBoardMessage::Detail(Event::PromptImageLoaded { id, request, report_error, result })
                .into()
        },
    )
}
