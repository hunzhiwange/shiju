use super::*;
use crate::app::chat_image_preview::storage::{copy_image, decode_bitmap, image_format};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::collections::HashMap;

#[cfg(target_os = "macos")]
mod macos;

const READ: &str = "无法读取附件";
const WRITE: &str = "复制失败：系统剪贴板不可用或访问被拒绝";
const SIZE: &str = "媒体输入或产物超出大小限制";

pub(in crate::app::resource_tabs::note_files) fn copy(
    kind: &'static str,
    files: &[Attachment],
    selected: SelectedContent,
    i18n: I18n,
    send: SendAction,
) -> Task<Message> {
    let gateway = client();
    let files = files.to_vec();
    Task::perform(
        async move {
            let gateway = gateway.map_err(|_| READ)?;
            let mut data = HashMap::new();
            let mut total = 0u64;
            for (_, id) in &selected.images {
                let file = files.iter().find(|f| &f.id == id && f.valid()).ok_or(READ)?;
                // Repeated images are downloaded once but each occupies space in HTML.
                total += file.size as u64;
                if total > vw_gateway_client::media::MAX_MEDIA_ASSET_BYTES {
                    return Err(SIZE);
                }
                if !data.contains_key(id) {
                    let bytes = gateway.download_note_file(kind, file).await.map_err(|_| READ)?;
                    data.insert(id.clone(), bytes);
                }
            }
            tokio::task::spawn_blocking(move || write(selected, data)).await.map_err(|_| WRITE)?
        },
        move |result| match result {
            Ok(()) => Message::CopyDone,
            Err(key) => send(Action::Opened(Err(i18n.__(key).to_owned()))),
        },
    )
}

fn write(selected: SelectedContent, data: HashMap<String, Vec<u8>>) -> Result<(), &'static str> {
    if let [(range, id)] = selected.images.as_slice()
        && *range == (0..selected.text.len())
    {
        let (bitmap, _) = decode_bitmap(data.get(id).ok_or(READ)?)?;
        return copy_image(&bitmap.into_rgba8());
    }
    let html = rich_text(&selected, &data)?;
    let text = plain_text(&selected)?;
    #[cfg(target_os = "macos")]
    return macos::write(&selected, &data, &html, &text);

    #[cfg(not(target_os = "macos"))]
    arboard::Clipboard::new().and_then(|mut c| c.set_html(html, Some(text))).map_err(|_| WRITE)
}

fn plain_text(selected: &SelectedContent) -> Result<String, &'static str> {
    let mut text = String::new();
    let mut offset = 0;
    for (range, _) in &selected.images {
        text.push_str(selected.text.get(offset..range.start).ok_or(READ)?);
        offset = range.end;
    }
    text.push_str(selected.text.get(offset..).ok_or(READ)?);
    Ok(text)
}

fn escape(output: &mut String, value: &str) {
    for ch in value.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\n' => output.push_str("<br>"),
            _ => output.push(ch),
        }
    }
}

fn rich_text(
    selected: &SelectedContent,
    data: &HashMap<String, Vec<u8>>,
) -> Result<String, &'static str> {
    let mut html = String::from("<div style=\"white-space:pre-wrap\">");
    let mut offset = 0;
    for (range, id) in &selected.images {
        escape(&mut html, selected.text.get(offset..range.start).ok_or(READ)?);
        let bytes = data.get(id).ok_or(READ)?;
        let format = image_format(bytes)?;
        html.push_str("<img alt=\"");
        escape(&mut html, selected.text.get(range.clone()).ok_or(READ)?);
        html.push_str("\" src=\"data:");
        html.push_str(format.to_mime_type());
        html.push_str(";base64,");
        STANDARD.encode_string(bytes, &mut html);
        html.push_str("\">");
        offset = range.end;
    }
    escape(&mut html, selected.text.get(offset..).ok_or(READ)?);
    html.push_str("</div>");
    Ok(html)
}

#[cfg(test)]
mod tests;
