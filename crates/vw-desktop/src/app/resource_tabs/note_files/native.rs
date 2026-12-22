use super::*;
use crate::app::message::task_board::{
    decode_inline_image, prepare_file, preview_bytes, read_clipboard_for_attachments, save_bytes,
};
use desktop_task_board::creation::{DraftAttachmentSource, PasteOutcome};
use gateway_desktop_settings::GatewayDesktopSettingsClient;
use iced::futures::SinkExt;
use std::time::Instant;

mod clipboard;
pub(super) use clipboard::copy;

pub(super) enum Source {
    Pick,
    Drop(Vec<PathBuf>),
    Paste(Vec<String>),
}

pub(super) fn thumbnail(
    kind: &'static str,
    file: Attachment,
    i18n: I18n,
    send: SendAction,
) -> Task<Message> {
    let gateway = client();
    let id = file.id.clone();
    Task::perform(
        async move {
            let bytes = gateway.ok()?.download_note_file(kind, &file).await.ok()?;
            decode_inline_image(bytes, i18n).await.ok()
        },
        move |handle| send(Action::Thumbnail(id.clone(), handle)),
    )
}

fn client() -> Result<GatewayDesktopSettingsClient, String> {
    let gateway = crate::app::config::gateway_client()?;
    Ok(GatewayDesktopSettingsClient::new(gateway.transport().clone()))
}

pub(super) fn upload(
    kind: &'static str,
    request: u64,
    source: Source,
    remaining: usize,
    i18n: I18n,
    send: SendAction,
) -> Task<Message> {
    let gateway = client();
    Task::run(
        iced::stream::channel(2, async move |mut output| {
            let mut uploaded = Vec::new();
            let mut failure = None;
            let items: Vec<_> = match source {
                Source::Drop(paths) => paths
                    .into_iter()
                    .map(|path| (String::new(), DraftAttachmentSource::LocalPath(path)))
                    .collect(),
                Source::Pick => rfd::AsyncFileDialog::new()
                    .set_title(i18n.__("添加附件"))
                    .pick_files()
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .map(|f| (f.file_name(), DraftAttachmentSource::LocalPath(f.path().to_owned())))
                    .collect(),
                Source::Paste(names) => {
                    let clipboard = tokio::task::spawn_blocking(move || {
                        read_clipboard_for_attachments(Vec::new(), names, MAX_FILES, i18n)
                    })
                    .await;
                    match clipboard {
                        Ok(PasteOutcome::Text(text)) => {
                            let _ = output.send(Action::Text(request, text)).await;
                            return;
                        }
                        Ok(PasteOutcome::Attachments { files, failures }) => {
                            failure = failures.into_iter().next();
                            files.into_iter().map(|f| (f.name, f.source)).collect()
                        }
                        Ok(PasteOutcome::Empty) => Vec::new(),
                        Ok(PasteOutcome::Error(error)) => {
                            failure = Some(error);
                            Vec::new()
                        }
                        Err(_) => {
                            failure = Some(i18n.__("无法读取附件").into());
                            Vec::new()
                        }
                    }
                }
            };
            let count = items.len();
            if count > remaining {
                failure = Some(i18n.__("每条记录最多添加 100 个附件").to_owned());
            } else if let Ok(gateway) = gateway {
                for (index, (name, source)) in items.into_iter().enumerate() {
                    let prepared = match source {
                        DraftAttachmentSource::Bytes(bytes) => Ok((name, bytes.to_vec())),
                        DraftAttachmentSource::LocalPath(path) => prepare_file(path, i18n).await,
                    };
                    let (name, bytes) = match prepared {
                        Ok(pair) => pair,
                        Err(error) => {
                            failure = Some(error);
                            continue;
                        }
                    };
                    let mut progress = Progress {
                        target: None,
                        name: name.clone(),
                        file_index: index + 1,
                        file_count: count,
                        sent_bytes: 0,
                        total_bytes: bytes.len(),
                        bytes_per_second: 0.0,
                        average_bytes_per_second: 0.0,
                    };
                    if output.send(Action::Progress(request, progress.clone())).await.is_err() {
                        return;
                    }
                    let mut updates = output.clone();
                    let start = Instant::now();
                    let mut last = start;
                    let result = gateway
                        .upload_note_file(kind, &name, bytes, move |sent| {
                            let elapsed = last.elapsed().as_secs_f64();
                            if elapsed < 0.2 && sent < progress.total_bytes {
                                return;
                            }
                            progress.bytes_per_second =
                                (sent - progress.sent_bytes) as f64 / elapsed.max(0.001);
                            progress.average_bytes_per_second =
                                sent as f64 / start.elapsed().as_secs_f64().max(0.001);
                            progress.sent_bytes = sent;
                            last = Instant::now();
                            let _ = updates.try_send(Action::Progress(request, progress.clone()));
                        })
                        .await;
                    match result {
                        Ok(file) => uploaded.push(file),
                        Err(_) => {
                            failure = Some(i18n.sprintf(
                                "%s 上传失败（%s）",
                                &[name.into(), i18n.__("无法保存附件").into()],
                            ))
                        }
                    }
                }
            } else {
                failure = Some(i18n.__("无法保存附件").into());
            }
            let _ = output.send(Action::Finished(request, uploaded, failure)).await;
        }),
        send,
    )
}

pub(super) async fn open(
    kind: &'static str,
    file: Attachment,
    preview: bool,
    i18n: I18n,
) -> Result<bool, String> {
    if !file.valid() {
        return Err(i18n.__("附件文件名无效").into());
    }
    let gateway = client().map_err(|_| i18n.__("无法读取附件"))?;
    let dest = if preview {
        None
    } else {
        let Some(dest) = rfd::AsyncFileDialog::new()
            .set_title(i18n.__("下载附件"))
            .set_file_name(&file.name)
            .save_file()
            .await
        else {
            return Ok(false);
        };
        Some(dest)
    };
    let bytes =
        gateway.download_note_file(kind, &file).await.map_err(|_| i18n.__("附件下载不完整"))?;
    if let Some(dest) = dest {
        save_bytes(dest.path().to_owned(), bytes, i18n).await
    } else {
        preview_bytes(&file.name, bytes.into(), i18n).await.map(|_| false)
    }
}
