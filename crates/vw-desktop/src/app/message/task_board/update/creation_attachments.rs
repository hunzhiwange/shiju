#[cfg(not(target_arch = "wasm32"))]
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_editor::components::markdown_editor::MarkdownFormat;
use desktop_task_board::creation::{DraftAttachment, DraftAttachmentSource, Event, PasteOutcome};
use desktop_task_board::detail::{
    AttachmentUploadProgress, AttachmentUploadResult, FORM_PROMPT_EDITOR_ID,
    PROMPT_IMAGE_ATTACHMENT_PREFIX, PromptImage,
};
use desktop_ui_controls::text_editor_context_menu::paste_action;
use iced::Task;
use iced::futures::{SinkExt, channel::mpsc};
use iced::widget::operation;
use vw_api_agent_scheduler::{
    MAX_TASK_ATTACHMENT_BYTES, MAX_TASK_ATTACHMENTS, valid_task_attachment_name,
};

use super::{message, next_agent_scheduler_status_generation};

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn is_supported_image_attachment(name: &str) -> bool {
    image::ImageFormat::from_path(name).is_ok_and(|format| format.reading_enabled())
}

#[cfg(target_arch = "wasm32")]
pub(in crate::app) fn is_supported_image_attachment(_name: &str) -> bool {
    false
}

fn can_edit_create_prompt(app: &App) -> bool {
    let board = &app.task_board;
    board.form_prompt.preview.is_none()
        && board
            .create
            .ai
            .as_ref()
            .is_none_or(|ai| !ai.model.open && ai.generation.is_none() && ai.preview.is_none())
}

fn existing_draft_paths(attachments: &[DraftAttachment]) -> Vec<PathBuf> {
    attachments
        .iter()
        .filter_map(|item| match &item.source {
            DraftAttachmentSource::LocalPath(path) => Some(path.clone()),
            DraftAttachmentSource::Bytes(_) => None,
        })
        .collect()
}

pub(super) fn pick(app: &mut App) -> Task<Message> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = app;
        Task::none()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let state = &mut app.task_board.create;
        if state.attachment_request.is_some() {
            return Task::none();
        }
        let remaining = MAX_TASK_ATTACHMENTS.saturating_sub(state.attachments.len());
        if remaining == 0 {
            return app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "每个任务最多添加 100 个附件",
                vec![],
            );
        }
        state.editor = None;
        app.task_board.form_prompt.toolbar_menu = None;
        app.task_board.form_prompt.context_menu = Default::default();
        let generation = next_agent_scheduler_status_generation();
        state.attachment_request = Some(generation);
        let existing_paths = existing_draft_paths(&state.attachments);
        let i18n = I18n::new(app.general_settings.desktop_locale);
        Task::perform(pick_files(existing_paths, remaining, i18n), move |result| {
            message(Event::AttachmentsPicked { generation, result })
        })
    }
}

pub(super) fn drop_file(app: &mut App, path: PathBuf) -> Task<Message> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (app, path);
        Task::none()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if app.task_board.create.submitting || app.task_board.task_board_is_import_mode {
            return Task::none();
        }
        let state = &mut app.task_board.create;
        state.pending_dropped_paths.push(path);
        if !state.drop_flush_scheduled && state.attachment_request.is_none() {
            state.drop_flush_scheduled = true;
            return Task::done(message(Event::FlushDroppedAttachments));
        }
        Task::none()
    }
}

pub(super) fn flush_dropped(app: &mut App) -> Task<Message> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = app;
        Task::none()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let board = &mut app.task_board;
        board.create.drop_flush_scheduled = false;
        if board.create.submitting
            || board.task_board_is_import_mode
            || board.create.attachment_request.is_some()
            || board.create.pending_dropped_paths.is_empty()
        {
            return Task::none();
        }
        let paths = std::mem::take(&mut board.create.pending_dropped_paths);
        let remaining = MAX_TASK_ATTACHMENTS.saturating_sub(board.create.attachments.len());
        if remaining == 0 {
            return app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "每个任务最多添加 100 个附件",
                vec![],
            );
        }
        board.create.editor = None;
        board.form_prompt.toolbar_menu = None;
        board.form_prompt.context_menu = Default::default();
        let generation = next_agent_scheduler_status_generation();
        board.create.attachment_request = Some(generation);
        let existing_paths = existing_draft_paths(&board.create.attachments);
        let i18n = I18n::new(app.general_settings.desktop_locale);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    inspect_paths(paths, &existing_paths, remaining, i18n)
                })
                .await
                .map_err(|_| i18n.__("无法读取附件").to_owned())?
            },
            move |result| message(Event::DroppedAttachmentsInspected { generation, result }),
        )
    }
}

pub(super) fn paste(app: &mut App) -> Task<Message> {
    start_paste(app, false)
}

pub(super) fn paste_attachments_only(app: &mut App) -> Task<Message> {
    start_paste(app, true)
}

fn start_paste(app: &mut App, attachments_only: bool) -> Task<Message> {
    #[cfg(target_arch = "wasm32")]
    {
        if attachments_only {
            return Task::none();
        }
        let generation = next_agent_scheduler_status_generation();
        app.task_board.create.attachment_request = Some(generation);
        iced::clipboard::read().map(move |content| {
            let outcome = match content {
                Some(text) if !text.is_empty() => PasteOutcome::Text(text),
                _ => PasteOutcome::Empty,
            };
            message(Event::PasteResolved { generation, outcome })
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let state = &mut app.task_board.create;
        if state.attachment_request.is_some() {
            return Task::none();
        }
        app.task_board.form_prompt.toolbar_menu = None;
        app.task_board.form_prompt.context_menu = Default::default();
        let generation = next_agent_scheduler_status_generation();
        state.attachment_request = Some(generation);
        let existing = state.attachments.clone();
        let i18n = I18n::new(app.general_settings.desktop_locale);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || read_clipboard(existing, i18n))
                    .await
                    .unwrap_or_else(|_| PasteOutcome::Error(i18n.__("无法读取附件").to_owned()))
            },
            move |outcome| {
                if attachments_only {
                    message(Event::PasteAttachmentsOnlyResolved { generation, outcome })
                } else {
                    message(Event::PasteResolved { generation, outcome })
                }
            },
        )
    }
}

pub(super) fn apply_picked(
    app: &mut App,
    result: Result<(Vec<DraftAttachment>, Vec<String>), String>,
) -> Task<Message> {
    let task = match result {
        Ok((files, failures)) => append_draft_attachments(app, files, failures, false),
        Err(error) => app.show_error_toast(error),
    };
    Task::batch([task, flush_dropped(app)])
}

pub(super) fn apply_dropped(
    app: &mut App,
    result: Result<(Vec<DraftAttachment>, Vec<String>), String>,
) -> Task<Message> {
    let task = match result {
        Ok((files, failures)) => {
            let toast = append_draft_attachments(app, files, failures, true);
            Task::batch([toast, focus_prompt_if_editing(app)])
        }
        Err(error) => app.show_error_toast(error),
    };
    Task::batch([task, flush_dropped(app)])
}

pub(super) fn apply_paste(app: &mut App, outcome: PasteOutcome) -> Task<Message> {
    let task = match outcome {
        PasteOutcome::Attachments { files, failures } => {
            let toast = append_draft_attachments(app, files, failures, true);
            Task::batch([toast, focus_prompt_if_editing(app)])
        }
        PasteOutcome::Text(text) => {
            if can_edit_create_prompt(app) {
                let board = &mut app.task_board;
                super::super::form_prompt::edit(
                    &mut board.form_prompt.history,
                    &mut board.task_board_prompt_editor,
                    paste_action(text),
                );
                board.task_board_draft.prompt = board.task_board_prompt_editor.text();
            }
            focus_prompt_if_editing(app)
        }
        PasteOutcome::Empty => focus_prompt_if_editing(app),
        PasteOutcome::Error(error) => {
            Task::batch([app.show_error_toast(error), focus_prompt_if_editing(app)])
        }
    };
    Task::batch([task, flush_dropped(app)])
}

pub(super) fn apply_paste_attachments_only(app: &mut App, outcome: PasteOutcome) -> Task<Message> {
    let task = match outcome {
        PasteOutcome::Attachments { files, failures } => {
            let toast = append_draft_attachments(app, files, failures, true);
            Task::batch([toast, focus_prompt_if_editing(app)])
        }
        PasteOutcome::Text(_) | PasteOutcome::Empty => Task::none(),
        PasteOutcome::Error(error) => app.show_error_toast(error),
    };
    Task::batch([task, flush_dropped(app)])
}

fn focus_prompt_if_editing(app: &App) -> Task<Message> {
    let board = &app.task_board;
    if board.form_prompt.preview.is_none()
        && board.create.ai.as_ref().is_none_or(|ai| ai.preview.is_none())
    {
        operation::focus(FORM_PROMPT_EDITOR_ID)
    } else {
        Task::none()
    }
}

fn append_draft_attachments(
    app: &mut App,
    files: Vec<DraftAttachment>,
    failures: Vec<String>,
    insert_inline_images: bool,
) -> Task<Message> {
    use crate::app::state::ToastKind;

    let remaining = MAX_TASK_ATTACHMENTS.saturating_sub(app.task_board.create.attachments.len());
    if files.len() > remaining {
        let i18n = I18n::new(app.general_settings.desktop_locale);
        let error = if remaining == 0 {
            i18n.__("每个任务最多添加 100 个附件").to_owned()
        } else {
            i18n.sprintf("此任务还可添加 %u 个附件，请减少选择数量。", &[remaining.into()])
        };
        return app.show_error_toast(error);
    }
    let mut added_images = Vec::new();
    let mut added = 0usize;
    {
        let state = &mut app.task_board.create;
        for file in files {
            let duplicate =
                state.attachments.iter().any(|existing| match (&existing.source, &file.source) {
                    (
                        DraftAttachmentSource::LocalPath(left),
                        DraftAttachmentSource::LocalPath(right),
                    ) => left == right,
                    _ => false,
                });
            if !duplicate {
                if is_supported_image_attachment(&file.name) {
                    added_images.push((file.id.clone(), file.name.clone()));
                }
                state.attachments.push(file);
                added += 1;
            }
        }
    }
    if insert_inline_images && !added_images.is_empty() && can_edit_create_prompt(app) {
        let board = &mut app.task_board;
        let before = board.form_prompt.history.snapshot(&board.task_board_prompt_editor);
        for (id, name) in added_images {
            let url = format!("{PROMPT_IMAGE_ATTACHMENT_PREFIX}{id}");
            MarkdownFormat::insert_image(&mut board.task_board_prompt_editor, &name, &url);
        }
        board.form_prompt.history.record(before, &board.task_board_prompt_editor);
        board.task_board_draft.prompt = board.task_board_prompt_editor.text();
    }
    match failures.first() {
        Some(error) => app.show_error_toast(error.clone()),
        None if added == 0 && !failures.is_empty() => {
            app.show_localized_toast(ToastKind::Error, "无法读取附件", vec![])
        }
        None => Task::none(),
    }
}

pub(in crate::app::message::task_board::update) fn refresh_draft_prompt_images(
    app: &mut App,
) -> Task<Message> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = app;
        Task::none()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let i18n = I18n::new(app.general_settings.desktop_locale);
        let board = &mut app.task_board;
        if !board.task_board_create_modal_open {
            return Task::none();
        }
        board
            .create
            .prompt_images
            .retain(|id, _| board.create.attachments.iter().any(|item| &item.id == id));
        let Some(preview) = board.form_prompt.preview.as_ref() else {
            return Task::none();
        };
        let ids: Vec<String> = preview
            .image_urls()
            .iter()
            .filter_map(|url| url.strip_prefix(PROMPT_IMAGE_ATTACHMENT_PREFIX))
            .map(str::to_owned)
            .collect();
        Task::batch(
            ids.into_iter().map(|id| load_draft_prompt_image(&mut board.create, id, false, i18n)),
        )
    }
}

pub(super) fn retry_draft_prompt_image(app: &mut App, id: String) -> Task<Message> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (app, id);
        Task::none()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let i18n = I18n::new(app.general_settings.desktop_locale);
        let board = &mut app.task_board;
        let Some(preview) = board.form_prompt.preview.as_ref() else {
            return Task::none();
        };
        if !preview
            .image_urls()
            .iter()
            .filter_map(|url| url.strip_prefix(PROMPT_IMAGE_ATTACHMENT_PREFIX))
            .any(|entry| entry == id.as_str())
        {
            return Task::none();
        }
        if !board.create.attachments.iter().any(|item| item.id == id) {
            return app.show_error_toast(i18n.__("无法预览附件").to_owned());
        }
        load_draft_prompt_image(&mut board.create, id, true, i18n)
    }
}

pub(super) fn draft_prompt_image_loaded(
    app: &mut App,
    id: String,
    request: u64,
    report_error: bool,
    result: Result<iced::widget::image::Handle, String>,
) -> Task<Message> {
    let state = &mut app.task_board.create;
    if !matches!(state.prompt_images.get(&id), Some(PromptImage::Loading(pending)) if *pending == request)
    {
        return Task::none();
    }
    if !state.attachments.iter().any(|item| item.id == id) {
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

#[cfg(not(target_arch = "wasm32"))]
fn load_draft_prompt_image(
    state: &mut desktop_task_board::creation::State,
    id: String,
    report_error: bool,
    i18n: I18n,
) -> Task<Message> {
    if state
        .prompt_images
        .get(&id)
        .is_some_and(|image| !report_error || !matches!(image, PromptImage::Failed))
    {
        return Task::none();
    }
    let Some(item) = state.attachments.iter().find(|item| item.id == id).cloned() else {
        return Task::none();
    };
    let request = next_agent_scheduler_status_generation();
    state.prompt_images.insert(id.clone(), PromptImage::Loading(request));
    Task::perform(decode_draft_image(item.source, i18n), move |result| {
        message(Event::DraftPromptImageLoaded { id, request, report_error, result })
    })
}

#[cfg(not(target_arch = "wasm32"))]
async fn decode_draft_image(
    source: DraftAttachmentSource,
    i18n: I18n,
) -> Result<iced::widget::image::Handle, String> {
    let content = load_draft_bytes(source, i18n).await?;
    let preview_error = i18n.__("无法预览附件");
    tokio::task::spawn_blocking(move || {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(content))
            .with_guessed_format()
            .map_err(|_| preview_error)?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(48 * 1024 * 1024);
        reader.limits(limits);
        let bitmap = reader.decode().map_err(|_| preview_error)?;
        let pixels = if bitmap.width() > 800 || bitmap.height() > 480 {
            bitmap.thumbnail(800, 480).into_rgba8()
        } else {
            bitmap.into_rgba8()
        };
        Ok(iced::widget::image::Handle::from_rgba(
            pixels.width(),
            pixels.height(),
            pixels.into_raw(),
        ))
    })
    .await
    .map_err(|_| preview_error)?
}

#[cfg(not(target_arch = "wasm32"))]
async fn pick_files(
    existing_paths: Vec<PathBuf>,
    remaining: usize,
    i18n: I18n,
) -> Result<(Vec<DraftAttachment>, Vec<String>), String> {
    let Some(files) = rfd::AsyncFileDialog::new().set_title(i18n.__("添加附件")).pick_files().await
    else {
        return Ok((Vec::new(), Vec::new()));
    };
    let paths: Vec<PathBuf> = files.into_iter().map(|file| file.path().to_owned()).collect();
    tokio::task::spawn_blocking(move || inspect_paths(paths, &existing_paths, remaining, i18n))
        .await
        .map_err(|_| i18n.__("无法读取附件").to_owned())?
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app::message::task_board::update) fn inspect_paths(
    paths: Vec<PathBuf>,
    existing_paths: &[PathBuf],
    remaining: usize,
    i18n: I18n,
) -> Result<(Vec<DraftAttachment>, Vec<String>), String> {
    let mut unique = Vec::new();
    for path in paths {
        let canonical = path.canonicalize().unwrap_or(path);
        if !existing_paths.contains(&canonical) && !unique.contains(&canonical) {
            unique.push(canonical);
        }
    }
    if unique.len() > remaining {
        return Err(if remaining == 0 {
            i18n.__("每个任务最多添加 100 个附件").to_owned()
        } else {
            i18n.sprintf("此任务还可添加 %u 个附件，请减少选择数量。", &[remaining.into()])
        });
    }
    let mut accepted = Vec::new();
    let mut failures = Vec::new();
    for path in unique {
        let display_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        match validate_local_file(&path, i18n) {
            Ok((name, size_bytes)) => {
                accepted.push(DraftAttachment {
                    id: new_attachment_id(),
                    name,
                    size_bytes,
                    source: DraftAttachmentSource::LocalPath(path),
                });
            }
            Err(error) => {
                failures.push(i18n.sprintf(
                    "无法添加 %s（%s）",
                    &[
                        display_format::truncate(&display_name, 60).into(),
                        display_format::truncate(&error, 140).into(),
                    ],
                ));
            }
        }
    }
    Ok((accepted, failures))
}

#[cfg(not(target_arch = "wasm32"))]
fn validate_local_file(path: &Path, i18n: I18n) -> Result<(String, usize), String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| valid_task_attachment_name(name))
        .ok_or_else(|| i18n.__("附件文件名无效").to_owned())?
        .to_owned();
    let metadata = path.metadata().map_err(|_| i18n.__("无法读取附件").to_owned())?;
    if !metadata.is_file() {
        return Err(i18n.__("无法读取附件").to_owned());
    }
    if metadata.len() > MAX_TASK_ATTACHMENT_BYTES as u64 {
        return Err(i18n.__("附件大小不能超过 8 MiB").to_owned());
    }
    std::fs::File::open(path).map_err(|_| i18n.__("无法读取附件").to_owned())?;
    Ok((name, metadata.len() as usize))
}

#[cfg(not(target_arch = "wasm32"))]
fn read_clipboard(existing: Vec<DraftAttachment>, i18n: I18n) -> PasteOutcome {
    let existing_paths = existing_draft_paths(&existing);
    let existing_names: Vec<String> = existing.iter().map(|item| item.name.clone()).collect();
    let remaining = MAX_TASK_ATTACHMENTS.saturating_sub(existing.len());
    read_clipboard_for_attachments(existing_paths, existing_names, remaining, i18n)
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn read_clipboard_for_attachments(
    existing_paths: Vec<PathBuf>,
    existing_names: Vec<String>,
    remaining: usize,
    i18n: I18n,
) -> PasteOutcome {
    let mut clipboard = match arboard::Clipboard::new() {
        Ok(clipboard) => clipboard,
        Err(error) => {
            return PasteOutcome::Error(
                i18n.sprintf("读取系统剪贴板失败：%s", &[error.to_string().into()]),
            );
        }
    };

    if let Ok(paths) = clipboard.get().file_list()
        && !paths.is_empty()
    {
        return match inspect_paths(paths, &existing_paths, remaining, i18n) {
            Ok((files, failures)) => PasteOutcome::Attachments { files, failures },
            Err(error) => PasteOutcome::Error(error),
        };
    }

    if let Ok(image) = clipboard.get_image() {
        return encode_clipboard_image_with_names(
            image.width,
            image.height,
            image.bytes.as_ref(),
            &existing_names,
            remaining,
            i18n,
        );
    }

    match clipboard.get_text() {
        Ok(text) if !text.is_empty() => PasteOutcome::Text(text),
        Ok(_) | Err(arboard::Error::ContentNotAvailable) => PasteOutcome::Empty,
        Err(_) => PasteOutcome::Error(i18n.__("读取系统剪贴板失败或访问被拒绝").to_owned()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn encode_clipboard_image(
    width: usize,
    height: usize,
    rgba_bytes: &[u8],
    existing: &[DraftAttachment],
    i18n: I18n,
) -> PasteOutcome {
    let names: Vec<String> = existing.iter().map(|item| item.name.clone()).collect();
    let remaining = MAX_TASK_ATTACHMENTS.saturating_sub(existing.len());
    encode_clipboard_image_with_names(width, height, rgba_bytes, &names, remaining, i18n)
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app::message::task_board::update) fn encode_clipboard_image_with_names(
    width: usize,
    height: usize,
    rgba_bytes: &[u8],
    existing_names: &[String],
    remaining: usize,
    i18n: I18n,
) -> PasteOutcome {
    if remaining == 0 {
        return PasteOutcome::Error(i18n.__("每个任务最多添加 100 个附件").to_owned());
    }
    let Ok(width) = u32::try_from(width) else {
        return PasteOutcome::Error(i18n.__("剪贴板图片数据无效").to_owned());
    };
    let Ok(height) = u32::try_from(height) else {
        return PasteOutcome::Error(i18n.__("剪贴板图片数据无效").to_owned());
    };
    let Some(bitmap) = image::RgbaImage::from_raw(width, height, rgba_bytes.to_vec()) else {
        return PasteOutcome::Error(i18n.__("剪贴板图片数据无效").to_owned());
    };
    let mut encoded = Vec::new();
    if bitmap.write_to(&mut std::io::Cursor::new(&mut encoded), image::ImageFormat::Png).is_err() {
        return PasteOutcome::Error(i18n.__("剪贴板图片数据无效").to_owned());
    }
    if encoded.len() > MAX_TASK_ATTACHMENT_BYTES {
        return PasteOutcome::Error(i18n.__("附件大小不能超过 8 MiB").to_owned());
    }
    let name = next_clipboard_image_name_from_names(existing_names);
    let size_bytes = encoded.len();
    PasteOutcome::Attachments {
        files: vec![DraftAttachment {
            id: new_attachment_id(),
            name,
            size_bytes,
            source: DraftAttachmentSource::Bytes(Arc::from(encoded)),
        }],
        failures: Vec::new(),
    }
}

pub(super) fn next_clipboard_image_name(existing: &[DraftAttachment]) -> String {
    let names: Vec<String> = existing.iter().map(|item| item.name.clone()).collect();
    next_clipboard_image_name_from_names(&names)
}

pub(in crate::app::message::task_board::update) fn next_clipboard_image_name_from_names(
    existing_names: &[String],
) -> String {
    let mut index = 1usize;
    loop {
        let candidate = format!("clipboard-{index}.png");
        if !existing_names.iter().any(|name| name == &candidate) {
            return candidate;
        }
        index += 1;
    }
}

fn new_attachment_id() -> String {
    format!("draft-attachment-{:032x}", rand::random::<u128>())
}

pub(super) fn rewrite_prompt_attachment_ids(
    prompt: &str,
    id_mappings: &[(String, String)],
) -> String {
    let mut rewritten = prompt.to_owned();
    for (draft_id, uploaded_id) in id_mappings {
        let from = format!("{PROMPT_IMAGE_ATTACHMENT_PREFIX}{draft_id}");
        let to = format!("{PROMPT_IMAGE_ATTACHMENT_PREFIX}{uploaded_id}");
        if rewritten.contains(&from) {
            rewritten = rewritten.replace(&from, &to);
        }
    }
    rewritten
}

pub(super) async fn upload_draft_attachments(
    client: &gateway_scheduler::GatewaySchedulerClient,
    scope: &vw_api_agent_scheduler::AgentSchedulerScopeDto,
    task_id: &str,
    attachments: Vec<DraftAttachment>,
    generation: u64,
    i18n: I18n,
    output: &mut mpsc::Sender<Event>,
) -> (AttachmentUploadResult, Vec<(String, String)>) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (client, scope, task_id, attachments, generation, i18n, output);
        (AttachmentUploadResult::default(), Vec::new())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        const SAMPLE_INTERVAL: Duration = Duration::from_millis(200);

        let mut result = AttachmentUploadResult::default();
        let mut id_mappings = Vec::new();
        let file_count = attachments.len();
        for (index, item) in attachments.into_iter().enumerate() {
            let draft_id = item.id;
            let name = item.name;
            let failure = |error: String| {
                i18n.sprintf(
                    "%s 上传失败（%s）",
                    &[
                        display_format::truncate(&name, 60).into(),
                        display_format::truncate(&error, 140).into(),
                    ],
                )
            };
            let content = match load_draft_bytes(item.source, i18n).await {
                Ok(bytes) => bytes,
                Err(error) => {
                    result.failures.push(failure(error));
                    continue;
                }
            };
            let mut progress = AttachmentUploadProgress {
                target: None,
                name: name.clone(),
                file_index: index + 1,
                file_count,
                sent_bytes: 0,
                total_bytes: content.len(),
                bytes_per_second: 0.0,
                average_bytes_per_second: 0.0,
            };
            let _ = output
                .send(Event::AttachmentUploadProgress { generation, progress: progress.clone() })
                .await;
            let mut updates = output.clone();
            let started = Instant::now();
            let mut sampled_at = started;
            let mut sampled_bytes = 0;
            let uploaded = client
                .agent_scheduler_upload_task_attachment_with_progress(
                    scope,
                    task_id,
                    &name,
                    content,
                    move |sent_bytes| {
                        let now = Instant::now();
                        let interval = now.duration_since(sampled_at);
                        let should_sample = interval >= SAMPLE_INTERVAL;
                        if !should_sample && sent_bytes < progress.total_bytes {
                            return;
                        }
                        if should_sample || sampled_bytes == 0 {
                            progress.bytes_per_second = (sent_bytes - sampled_bytes) as f64
                                / interval.as_secs_f64().max(0.001);
                            sampled_at = now;
                            sampled_bytes = sent_bytes;
                        }
                        progress.sent_bytes = sent_bytes;
                        progress.average_bytes_per_second = sent_bytes as f64
                            / now.duration_since(started).as_secs_f64().max(0.001);
                        let _ = updates.try_send(Event::AttachmentUploadProgress {
                            generation,
                            progress: progress.clone(),
                        });
                    },
                )
                .await;
            match uploaded {
                Ok(attachment) => {
                    id_mappings.push((draft_id, attachment.id.clone()));
                    result.uploaded.push(attachment);
                }
                Err(error) => result.failures.push(failure(error)),
            }
        }
        (result, id_mappings)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app::message::task_board::update) async fn load_draft_bytes(
    source: DraftAttachmentSource,
    i18n: I18n,
) -> Result<Vec<u8>, String> {
    match source {
        DraftAttachmentSource::Bytes(bytes) => {
            if bytes.len() > MAX_TASK_ATTACHMENT_BYTES {
                return Err(i18n.__("附件大小不能超过 8 MiB").to_owned());
            }
            Ok(bytes.to_vec())
        }
        DraftAttachmentSource::LocalPath(path) => tokio::task::spawn_blocking(move || {
            let read_error = || i18n.__("无法读取附件").to_owned();
            let limit_error = || i18n.__("附件大小不能超过 8 MiB").to_owned();
            let metadata = path.metadata().map_err(|_| read_error())?;
            if !metadata.is_file() {
                return Err(read_error());
            }
            if metadata.len() > MAX_TASK_ATTACHMENT_BYTES as u64 {
                return Err(limit_error());
            }
            let file = std::fs::File::open(&path).map_err(|_| read_error())?;
            let mut content = Vec::new();
            file.take((MAX_TASK_ATTACHMENT_BYTES + 1) as u64)
                .read_to_end(&mut content)
                .map_err(|_| read_error())?;
            if content.len() > MAX_TASK_ATTACHMENT_BYTES {
                return Err(limit_error());
            }
            Ok(content)
        })
        .await
        .map_err(|_| i18n.__("无法读取附件").to_owned())?,
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "creation_attachments_tests.rs"]
mod creation_attachments_tests;
