#[derive(Debug, Clone)]
pub enum ClipboardPastePayload {
    Text(String),
    AttachmentPath(String),
    Empty,
    Error(String),
    LocalizedError { source: &'static str, arguments: Vec<desktop_i18n::format::Argument> },
}

#[cfg(not(target_arch = "wasm32"))]
pub type PersistClipboardImage = fn(u32, u32, &[u8]) -> Result<String, desktop_i18n::project::ProjectFeedback>;
use iced::Task;

pub fn read_clipboard_for_input(
    #[cfg(not(target_arch = "wasm32"))] persist_clipboard_image_attachment: PersistClipboardImage,
) -> Task<ClipboardPastePayload> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Task::perform(async move { read_native_clipboard_payload(persist_clipboard_image_attachment) }, |payload| payload)
    }

    #[cfg(target_arch = "wasm32")]
    {
        iced::clipboard::read()
            .map(|content| clipboard_text_payload(content))
    }
}

fn contains_input_reference(text: &str) -> bool {
    use desktop_chat_tools::state::ManualContextItem;
    use desktop_editor::components::input_mention_highlighter::mention_ranges;

    if text.contains("[[") && !ManualContextItem::parse_paste(text, |_| true).1.is_empty() {
        return true;
    }
    text.contains('@') && mention_ranges(text).into_iter().any(|range| {
        let path = &text[range.start + 1..range.end];
        !text[..range.start].ends_with(|c: char| c.is_ascii_alphanumeric())
            || path.contains(['/', '\\'])
    })
}

fn clipboard_text_payload(content: Option<String>) -> ClipboardPastePayload {
    match content {
        Some(content) if !content.is_empty() => {
            // Converting a copied chat message into a document loses its inline selections.
            if content.len() > pasted_text_cache::PASTED_TEXT_FILE_REFERENCE_THRESHOLD_CHARS
                && desktop_chat_tools::text_safety::is_safe_for_text_editor(&content)
                && contains_input_reference(&content)
            {
                return ClipboardPastePayload::Text(content);
            }
            match pasted_text_cache::cache_large_pasted_text(&content) {
                Ok(Some(path)) => {
                    ClipboardPastePayload::AttachmentPath(path.to_string_lossy().into_owned())
                }
                Ok(None) => ClipboardPastePayload::Text(content),
                Err(error) => ClipboardPastePayload::LocalizedError {
                    source: "缓存粘贴文本失败：%s",
                    arguments: vec![error.to_string().into()],
                },
            }
        }
        _ => ClipboardPastePayload::Empty,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn clipboard_image_dimensions(width: usize, height: usize) -> Result<(u32, u32), &'static str> {
    let width = u32::try_from(width).map_err(|_| "剪贴板图片宽度超出范围")?;
    let height = u32::try_from(height).map_err(|_| "剪贴板图片高度超出范围")?;
    Ok((width, height))
}

#[cfg(not(target_arch = "wasm32"))]
fn clipboard_attachment_payload(
    result: Result<String, desktop_i18n::project::ProjectFeedback>,
) -> ClipboardPastePayload {
    match result {
        Ok(path) => ClipboardPastePayload::AttachmentPath(path),
        Err(error) => ClipboardPastePayload::LocalizedError {
            source: error.source,
            arguments: error.arguments,
        },
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read_native_clipboard_payload(persist_clipboard_image_attachment: PersistClipboardImage) -> ClipboardPastePayload {
    let mut clipboard = match arboard::Clipboard::new() {
        Ok(clipboard) => clipboard,
        Err(error) => {
            return ClipboardPastePayload::LocalizedError {
                source: "读取系统剪贴板失败：%s",
                arguments: vec![error.to_string().into()],
            };
        }
    };

    if let Ok(image) = clipboard.get_image() {
        let (width, height) = match clipboard_image_dimensions(image.width, image.height) {
            Ok(dimensions) => dimensions,
            Err(error) => return ClipboardPastePayload::Error(error.to_string()),
        };

        return clipboard_attachment_payload(persist_clipboard_image_attachment(
            width,
            height,
            image.bytes.as_ref(),
        ));
    }

    match clipboard.get_text() {
        Ok(text) => clipboard_text_payload(Some(text)),
        Err(arboard::Error::ContentNotAvailable) => ClipboardPastePayload::Empty,
        Err(_) => ClipboardPastePayload::LocalizedError {
            source: "读取系统剪贴板失败或访问被拒绝",
            arguments: vec![],
        },
    }
}
#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod clipboard_tests;
