use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::app::Message;
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use axum::body::Bytes;
use desktop_task_board::creation::DraftAttachment;
use desktop_task_board::detail::{
    AttachmentUploadProgress, AttachmentUploadResult, CommentTarget, Event, PromptInsertTarget,
};
use iced::Task;
use iced::futures::{SinkExt, channel::mpsc};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskAttachmentDto, MAX_TASK_ATTACHMENT_BYTES, valid_task_attachment_name,
};

use super::resolve_task_board_scheduler_scope;
use crate::app::message::task_board::fetch_task_attachment;

pub(super) fn upload(
    project: String,
    task: String,
    target: Option<CommentTarget>,
    remaining: usize,
    request: u64,
    i18n: I18n,
) -> Task<Message> {
    Task::run(
        iced::stream::channel(2, async move |mut output| {
            let result = upload_files(
                &project,
                &task,
                target.as_ref(),
                remaining,
                request,
                i18n,
                &mut output,
            )
            .await;
            let _ = output
                .send(Event::AttachmentUploadFinished {
                    request,
                    target,
                    prompt_insert: None,
                    result,
                })
                .await;
        }),
        |event| TaskBoardMessage::Detail(event).into(),
    )
}

pub(super) fn upload_paths(
    project: String,
    task: String,
    target: Option<CommentTarget>,
    prompt_insert: Option<PromptInsertTarget>,
    paths: Vec<PathBuf>,
    remaining: usize,
    request: u64,
    i18n: I18n,
) -> Task<Message> {
    Task::run(
        iced::stream::channel(2, async move |mut output| {
            let inspected = tokio::task::spawn_blocking(move || {
                super::super::creation::attachments::inspect_paths(paths, &[], remaining, i18n)
            })
            .await
            .map_err(|_| i18n.__("无法读取附件").to_owned());
            let result = match inspected {
                Ok(Ok((files, failures))) => {
                    upload_items(
                        &project,
                        &task,
                        target.as_ref(),
                        files,
                        failures,
                        remaining,
                        request,
                        i18n,
                        &mut output,
                    )
                    .await
                }
                Ok(Err(error)) | Err(error) => Err(error),
            };
            let _ = output
                .send(Event::AttachmentUploadFinished { request, target, prompt_insert, result })
                .await;
        }),
        |event| TaskBoardMessage::Detail(event).into(),
    )
}

pub(super) fn upload_drafts(
    project: String,
    task: String,
    target: Option<CommentTarget>,
    prompt_insert: Option<PromptInsertTarget>,
    files: Vec<DraftAttachment>,
    failures: Vec<String>,
    remaining: usize,
    request: u64,
    i18n: I18n,
) -> Task<Message> {
    Task::run(
        iced::stream::channel(2, async move |mut output| {
            let result = upload_items(
                &project,
                &task,
                target.as_ref(),
                files,
                failures,
                remaining,
                request,
                i18n,
                &mut output,
            )
            .await;
            let _ = output
                .send(Event::AttachmentUploadFinished { request, target, prompt_insert, result })
                .await;
        }),
        |event| TaskBoardMessage::Detail(event).into(),
    )
}

async fn upload_files(
    project: &str,
    task: &str,
    target: Option<&CommentTarget>,
    remaining: usize,
    request: u64,
    i18n: I18n,
    output: &mut mpsc::Sender<Event>,
) -> Result<AttachmentUploadResult, String> {
    const SAMPLE_INTERVAL: Duration = Duration::from_millis(200);

    let mut result = AttachmentUploadResult::default();
    let Some(files) = rfd::AsyncFileDialog::new().set_title(i18n.__("添加附件")).pick_files().await
    else {
        return Ok(result);
    };
    let file_count = files.len();
    if file_count > remaining {
        return Err(i18n.sprintf("此任务还可添加 %u 个附件，请减少选择数量。", &[remaining.into()]));
    }
    let gateway = crate::app::config::gateway_client()?;
    let scope = resolve_task_board_scheduler_scope(project).await?;
    let client = gateway_scheduler::GatewaySchedulerClient::new(gateway.transport().clone());
    for (index, file) in files.into_iter().enumerate() {
        let failure = |error: String| {
            i18n.sprintf(
                "%s 上传失败（%s）",
                &[
                    display_format::truncate(&file.file_name(), 60).into(),
                    display_format::truncate(&error, 140).into(),
                ],
            )
        };
        let (name, content) = match prepare_file(file.path().to_owned(), i18n).await {
            Ok(file) => file,
            Err(error) => {
                result.failures.push(failure(error));
                continue;
            }
        };
        let mut progress = AttachmentUploadProgress {
            target: target.cloned(),
            name: name.clone(),
            file_index: index + 1,
            file_count,
            sent_bytes: 0,
            total_bytes: content.len(),
            bytes_per_second: 0.0,
            average_bytes_per_second: 0.0,
        };
        if output
            .send(Event::AttachmentUploadProgress { request, progress: progress.clone() })
            .await
            .is_err()
        {
            break;
        }
        let mut updates = output.clone();
        let started = Instant::now();
        let mut sampled_at = started;
        let mut sampled_bytes = 0;
        let uploaded = client
            .agent_scheduler_upload_task_attachment_with_progress(
                &scope,
                task,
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
                        progress.bytes_per_second =
                            (sent_bytes - sampled_bytes) as f64 / interval.as_secs_f64().max(0.001);
                        sampled_at = now;
                        sampled_bytes = sent_bytes;
                    }
                    progress.sent_bytes = sent_bytes;
                    progress.average_bytes_per_second =
                        sent_bytes as f64 / now.duration_since(started).as_secs_f64().max(0.001);
                    let _ = updates.try_send(Event::AttachmentUploadProgress {
                        request,
                        progress: progress.clone(),
                    });
                },
            )
            .await;
        match uploaded {
            Ok(attachment) => result.uploaded.push(attachment),
            Err(error) => result.failures.push(failure(error)),
        }
    }
    Ok(result)
}

async fn upload_items(
    project: &str,
    task: &str,
    target: Option<&CommentTarget>,
    files: Vec<DraftAttachment>,
    failures: Vec<String>,
    remaining: usize,
    request: u64,
    i18n: I18n,
    output: &mut mpsc::Sender<Event>,
) -> Result<AttachmentUploadResult, String> {
    const SAMPLE_INTERVAL: Duration = Duration::from_millis(200);

    let file_count = files.len();
    if file_count > remaining {
        return Err(if remaining == 0 {
            i18n.__("每个任务最多添加 100 个附件").to_owned()
        } else {
            i18n.sprintf("此任务还可添加 %u 个附件，请减少选择数量。", &[remaining.into()])
        });
    }
    let mut result = AttachmentUploadResult { uploaded: Vec::new(), failures };
    if file_count == 0 {
        return Ok(result);
    }
    let gateway = crate::app::config::gateway_client()?;
    let scope = resolve_task_board_scheduler_scope(project).await?;
    let client = gateway_scheduler::GatewaySchedulerClient::new(gateway.transport().clone());
    for (index, item) in files.into_iter().enumerate() {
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
        let content =
            match super::super::creation::attachments::load_draft_bytes(item.source, i18n).await {
                Ok(bytes) => bytes,
                Err(error) => {
                    result.failures.push(failure(error));
                    continue;
                }
            };
        let mut progress = AttachmentUploadProgress {
            target: target.cloned(),
            name: name.clone(),
            file_index: index + 1,
            file_count,
            sent_bytes: 0,
            total_bytes: content.len(),
            bytes_per_second: 0.0,
            average_bytes_per_second: 0.0,
        };
        if output
            .send(Event::AttachmentUploadProgress { request, progress: progress.clone() })
            .await
            .is_err()
        {
            break;
        }
        let mut updates = output.clone();
        let started = Instant::now();
        let mut sampled_at = started;
        let mut sampled_bytes = 0;
        let uploaded = client
            .agent_scheduler_upload_task_attachment_with_progress(
                &scope,
                task,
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
                        progress.bytes_per_second =
                            (sent_bytes - sampled_bytes) as f64 / interval.as_secs_f64().max(0.001);
                        sampled_at = now;
                        sampled_bytes = sent_bytes;
                    }
                    progress.sent_bytes = sent_bytes;
                    progress.average_bytes_per_second =
                        sent_bytes as f64 / now.duration_since(started).as_secs_f64().max(0.001);
                    let _ = updates.try_send(Event::AttachmentUploadProgress {
                        request,
                        progress: progress.clone(),
                    });
                },
            )
            .await;
        match uploaded {
            Ok(attachment) => result.uploaded.push(attachment),
            Err(error) => result.failures.push(failure(error)),
        }
    }
    Ok(result)
}

pub(in crate::app) async fn prepare_file(
    path: PathBuf,
    i18n: I18n,
) -> Result<(String, Vec<u8>), String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| valid_task_attachment_name(name))
        .ok_or_else(|| i18n.__("附件文件名无效"))?
        .to_owned();
    let content = tokio::task::spawn_blocking(move || read_file(&path, i18n))
        .await
        .map_err(|_| i18n.__("无法读取附件"))??;
    Ok((name, content))
}

fn read_file(path: &Path, i18n: I18n) -> Result<Vec<u8>, String> {
    let read_error = || i18n.__("无法读取附件");
    let limit_error = || i18n.__("附件大小不能超过 8 MiB");
    let metadata = path.metadata().map_err(|_| read_error())?;
    if !metadata.is_file() {
        return Err(read_error().into());
    }
    if metadata.len() > MAX_TASK_ATTACHMENT_BYTES as u64 {
        return Err(limit_error().into());
    }
    let file = std::fs::File::open(path).map_err(|_| read_error())?;
    let mut content = Vec::new();
    file.take((MAX_TASK_ATTACHMENT_BYTES + 1) as u64)
        .read_to_end(&mut content)
        .map_err(|_| read_error())?;
    if content.len() > MAX_TASK_ATTACHMENT_BYTES {
        return Err(limit_error().into());
    }
    Ok(content)
}

pub(super) async fn download(
    project: String,
    task: String,
    attachment: AgentSchedulerTaskAttachmentDto,
    i18n: I18n,
) -> Result<bool, String> {
    if !valid_task_attachment_name(&attachment.name) {
        return Err(i18n.__("附件文件名无效").into());
    }
    let gateway = crate::app::config::gateway_client()?;
    let scope = resolve_task_board_scheduler_scope(&project).await?;
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title(i18n.__("下载附件"))
        .set_file_name(&attachment.name)
        .save_file()
        .await
    else {
        return Ok(false);
    };
    let content =
        fetch_task_attachment(&gateway, &scope, &task, &attachment, i18n.__("附件下载不完整"))
            .await?;
    save_bytes(file.path().to_owned(), content, i18n).await
}

pub(in crate::app) async fn save_bytes(
    path: PathBuf,
    content: Vec<u8>,
    i18n: I18n,
) -> Result<bool, String> {
    let save_error = i18n.__("无法保存附件");
    tokio::task::spawn_blocking(move || {
        let parent = path.parent().ok_or(save_error)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|_| save_error)?;
        temporary.write_all(&content).map_err(|_| save_error)?;
        temporary.persist(path).map_err(|_| save_error)?;
        Ok(true)
    })
    .await
    .map_err(|_| save_error)?
}

pub(super) async fn preview(
    project: String,
    task: String,
    attachment: AgentSchedulerTaskAttachmentDto,
    i18n: I18n,
) -> Result<(), String> {
    let gateway = crate::app::config::gateway_client()?;
    let scope = resolve_task_board_scheduler_scope(&project).await?;
    let content = Bytes::from(
        fetch_task_attachment(&gateway, &scope, &task, &attachment, i18n.__("附件下载不完整"))
            .await?,
    );
    preview_bytes(&attachment.name, content, i18n).await
}

pub(in crate::app) async fn preview_bytes(
    name: &str,
    content: Bytes,
    i18n: I18n,
) -> Result<(), String> {
    let content_type =
        mime_guess::from_path(name).first_raw().unwrap_or("application/octet-stream");
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|_| i18n.__("无法预览附件"))?;
    let address = listener.local_addr().map_err(|_| i18n.__("无法预览附件"))?;
    let path = format!("/{:032x}", rand::random::<u128>());
    let router = axum::Router::new().route(
        &path,
        axum::routing::get(move || {
            let content = content.clone();
            async move {
                (
                    [
                        ("content-type", content_type),
                        ("content-disposition", "inline"),
                        ("cache-control", "no-store"),
                        ("content-security-policy", "sandbox; default-src 'none'"),
                        ("cross-origin-resource-policy", "same-origin"),
                        ("x-content-type-options", "nosniff"),
                    ],
                    content,
                )
            }
        }),
    );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(tokio::time::sleep(Duration::from_secs(300)))
            .await;
    });
    if open::that_detached(format!("http://{address}{path}")).is_err() {
        server.abort();
        return Err(i18n.__("无法打开浏览器，请检查系统默认浏览器设置后重试").into());
    }
    Ok(())
}

pub(super) async fn inline_image(
    project: String,
    task: String,
    attachment: AgentSchedulerTaskAttachmentDto,
    i18n: I18n,
) -> Result<iced::widget::image::Handle, String> {
    let gateway = crate::app::config::gateway_client()?;
    let scope = resolve_task_board_scheduler_scope(&project).await?;
    let content =
        fetch_task_attachment(&gateway, &scope, &task, &attachment, i18n.__("附件下载不完整"))
            .await?;
    decode_inline_image(content, i18n).await
}

pub(in crate::app) async fn decode_inline_image(
    content: Vec<u8>,
    i18n: I18n,
) -> Result<iced::widget::image::Handle, String> {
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
