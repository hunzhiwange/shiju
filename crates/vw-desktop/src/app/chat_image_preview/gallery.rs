use super::{Event, Source};
use crate::app::components::chat_panel::message_view::workspace_links;
use crate::app::message::chat::media_jobs;
use crate::app::models::ChatRole;
use crate::app::{App, Message};
use desktop_chat_input::input_panel::attachment::{
    AttachmentDisplayKind, parse_attachment_markers,
};
use desktop_chat_view::message_view::{
    ParsedChatBlock,
    markdown::{MarkdownBlock, MarkdownBlockKind, parse_markdown_blocks},
    markdown_links::LinkTarget,
    parse::{hash_chat_content, owned_blocks_from_raw},
    text::task_session_visible_text,
    tool_summaries::normalized_visible_text,
};
use std::borrow::Cow;
use vw_gateway_client::media::MediaAssetSource;

#[derive(Clone, Debug)]
pub(super) struct Gallery {
    pub(super) items: Vec<Source>,
    pub(super) index: usize,
}

impl Gallery {
    pub(super) fn window(&self) -> Option<iced::window::Id> {
        match self.current() {
            Source::NoteAttachment { window, .. } => *window,
            _ => None,
        }
    }

    pub(super) fn note(
        kind: &'static str,
        files: &[gateway_desktop_settings::note_files::Attachment],
        selected: &str,
        window: Option<iced::window::Id>,
        target: Option<u64>,
    ) -> Option<Self> {
        let items: Vec<_> = files
            .iter()
            .filter(|file| file.valid() && super::storage::supports_image(&file.name))
            .map(|file| Source::NoteAttachment { kind, file: file.clone(), window, target })
            .collect();
        let index = items.iter().position(|item| {
            matches!(item, Source::NoteAttachment { file, .. } if file.id == selected)
        })?;
        Some(Self { items, index })
    }

    pub(super) fn new(app: &App, selected: Source) -> Self {
        let items = match &selected {
            Source::TaskAttachment { .. } => task_images(app),
            Source::Message { session_id, .. }
                if session_id == &app.session_state.active_session_id =>
            {
                conversation(app)
            }
            Source::Gateway { session_id, .. }
                if Some(session_id) == app.session_state.active_session_id.as_ref() =>
            {
                conversation(app)
            }
            Source::Draft(_) => media_jobs::local_edit_images(&app.session_state.files)
                .map(|(_, path)| Source::Draft(path.to_owned()))
                .collect(),
            Source::Queued { created_ms, .. } => app
                .current_session_runtime_ref()
                .and_then(|runtime| {
                    runtime
                        .request_lifecycle
                        .queue
                        .iter()
                        .find(|item| item.created_ms == *created_ms)
                })
                .into_iter()
                .flat_map(|item| media_jobs::local_edit_images(&item.attachments))
                .map(|(_, path)| Source::Queued { path: path.to_owned(), created_ms: *created_ms })
                .collect(),
            _ => Vec::new(),
        };
        match items.iter().position(|item| item == &selected) {
            Some(index) => Self { items, index },
            None => Self { items: vec![selected], index: 0 },
        }
    }

    pub(super) fn current(&self) -> &Source {
        &self.items[self.index]
    }
}

fn task_images(app: &App) -> Vec<Source> {
    use desktop_task_board::detail::{ActivityTab, CommentTarget, PROMPT_IMAGE_ATTACHMENT_PREFIX};
    use std::collections::{HashMap, HashSet};

    let board = &app.task_board;
    let state = &board.detail;
    let Some(detail) = &state.data else { return Vec::new() };
    let mut files: HashMap<_, _> = detail
        .attachments
        .iter()
        .filter(|file| super::storage::supports_image(&file.name))
        .map(|file| (file.id.as_str(), file))
        .collect();
    let comments = &detail.collaboration.comments;
    let drafts = &state.comment_drafts;
    let linked: HashSet<_> = comments
        .iter()
        .flat_map(|note| &note.file_ids)
        .chain(drafts.values().flat_map(|draft| &draft.file_ids))
        .map(String::as_str)
        .collect();
    let document = state
        .prompt_draft
        .as_ref()
        .and_then(|draft| draft.preview.as_ref())
        .or_else(|| {
            board
                .form_prompt
                .preview
                .as_ref()
                .filter(|_| board.task_board_editing_task_id.as_ref() == Some(&state.task_id))
        })
        .unwrap_or(&state.prompt_markdown.document);
    let mut ids: Vec<_> = document
        .image_urls()
        .iter()
        .filter_map(|url| url.strip_prefix(PROMPT_IMAGE_ATTACHMENT_PREFIX))
        .collect();
    ids.extend(
        detail.attachments.iter().map(|file| file.id.as_str()).filter(|id| !linked.contains(id)),
    );

    // The activity feed is flat. Other tabs keep replies in their parent thread.
    let flat = state.activity_tab == ActivityTab::Activity;
    let mut notes = Vec::new();
    let mut replies = HashMap::<&str, Vec<&str>>::new();
    for note in comments {
        if !flat && let Some(parent) = note.reply_to.as_deref() {
            if !note.deleted {
                replies.entry(parent).or_default().extend(note.file_ids.iter().map(String::as_str));
            }
        } else {
            notes.push(note);
        }
    }
    notes.sort_by_key(|note| u64::try_from(note.created_at_ms.0).unwrap_or_default());
    if board.detail_activity_newest_first {
        notes.reverse();
    }
    for note in notes {
        if !note.deleted {
            ids.extend(note.file_ids.iter().map(String::as_str));
        }
        if let Some(children) = replies.remove(note.id.as_str()) {
            ids.extend(children);
        }
        if !flat && let Some(draft) = drafts.get(&CommentTarget::Reply(note.id.clone())) {
            ids.extend(draft.file_ids.iter().map(String::as_str));
        }
    }
    if let Some(draft) = drafts.get(&CommentTarget::Task) {
        ids.extend(draft.file_ids.iter().map(String::as_str));
    }

    // Inline images also appear in the attachment strip.
    ids.into_iter()
        .filter_map(|id| files.remove(id))
        .map(|file| Source::TaskAttachment {
            project: state.project.clone(),
            task: state.task_id.clone(),
            file: file.clone(),
        })
        .collect()
}

fn conversation(app: &App) -> Vec<Source> {
    let session = app.session_state.active_session_id.as_deref();
    let base = app.current_session_runtime_ref().map_or(0, |runtime| runtime.stream_save.seq_base);
    let sequence = move |index: usize| base.saturating_add(index as u64);
    let links = workspace_links(app, session, sequence);
    let mut items = Vec::new();
    for (index, message) in app.chat_view.chat.iter().enumerate() {
        let raw = message.content.as_str();
        let assistant = message.role == ChatRole::Assistant;
        let has_image = raw.contains("IMAGE:");
        if !has_image && !(assistant && raw.contains('.') && raw.contains(['[', '/', '`'])) {
            continue;
        }

        let text = if message.role == ChatRole::User {
            task_session_visible_text(raw)
        } else {
            Cow::Borrowed(raw)
        };
        let cache = app
            .chat_view
            .chat_render_cache
            .get(&index)
            .filter(|entry| entry.content_hash == hash_chat_content(&text));
        let parsed;
        let blocks: &[_] = if !matches!(message.role, ChatRole::Assistant | ChatRole::Tool) {
            &[]
        } else if let Some(entry) = cache {
            &entry.blocks
        } else {
            parsed = owned_blocks_from_raw(&text);
            &parsed
        };
        if (has_image || raw.contains("DOCUMENT:") || raw.contains("Document:"))
            && blocks.iter().all(|block| matches!(block, ParsedChatBlock::Text { .. }))
        {
            let (_, attachments) = parse_attachment_markers(&text);
            if !attachments.is_empty() {
                for (slot, attachment) in attachments.into_iter().enumerate() {
                    if attachment.kind == AttachmentDisplayKind::Image {
                        items.push(Source::attachment(
                            attachment.path,
                            session,
                            sequence(index),
                            slot,
                        ));
                    }
                }
                continue;
            }
        }
        if !assistant {
            continue;
        }

        let start = items.len();
        let mut add_target = |target: &LinkTarget| {
            if let Some(target @ LinkTarget::File(_)) = (links.visible)(target)
                && let Message::ChatImagePreview(event) = (links.open)(Some(index), target)
                && let Event::Open(source) = *event
                && !items[start..].contains(&source)
            {
                items.push(source);
            }
        };
        if let Some(entry) = cache {
            let texts = if entry.has_special_blocks {
                entry.special_text_blocks.as_slice()
            } else {
                std::slice::from_ref(&entry.display_text)
            };
            for (part, text) in texts.iter().enumerate() {
                let key = ((index as u64) << 32) | part as u64;
                if let Some(markdown) = app.chat_view.chat_markdown_blocks.get(&key) {
                    visit_links(markdown, &mut add_target);
                } else {
                    visit_links(&parse_markdown_blocks(text), &mut add_target);
                }
            }
        } else {
            for block in blocks {
                if let ParsedChatBlock::Text { content } = block
                    && let Some(text) = normalized_visible_text(content)
                {
                    visit_links(&parse_markdown_blocks(&text), &mut add_target);
                }
            }
        }
    }
    if let Some((key, jobs)) = media_jobs::active_jobs(app) {
        for entry in jobs {
            let Some(result) = entry.result() else { continue };
            for asset in &result.assets {
                if matches!(asset.source, MediaAssetSource::Image { .. }) {
                    items.push(key.image_source(entry.reference.id, asset));
                }
            }
        }
    }
    items
}

fn visit_links(blocks: &[MarkdownBlock], mut visit: impl FnMut(&LinkTarget)) {
    for block in blocks {
        let cells = match &block.kind {
            MarkdownBlockKind::Table(table) => table.rows.as_slice(),
            _ => &[],
        };
        for span in block.inline.iter().chain(cells.iter().flatten().flatten()) {
            if let Some(target) = &span.target {
                visit(target);
            }
        }
    }
}
