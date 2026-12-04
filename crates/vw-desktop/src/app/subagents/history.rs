use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::LazyLock;

use desktop_chat_tools::tool_text_support::ToolTextState;
use desktop_chat_tools::tools::tool_parse::tool_name_from_raw;
use desktop_chat_view::chat_ui::{ChatMarkdownSelection, update_markdown_selection};
use desktop_chat_view::message_view::{
    ParsedChatBlock, bubble,
    markdown::{MarkdownBlock, parse_markdown_blocks},
    parse::{hash_chat_content, owned_blocks_from_raw},
    render_cache::build_render_cache_entry_from_blocks,
    render_snapshot::{Action as ChatAction, MessageViewSnapshot},
    text::task_session_visible_text,
    tool_summaries::normalized_visible_text,
};
use desktop_chat_view::panel::{chat_message_column, conversation_scrollable};
use desktop_chat_view::render_cache::ChatRenderCacheEntry;
use desktop_i18n::I18n;
use iced::widget::{Id, text_editor};
use iced::{Element, Length, Task};
use session_ui_types::{ChatMessage, ChatRole};

use super::{Detail, Event, message, tools};
use crate::app::components::chat_panel::{message_view, utils::is_recent_copy};
use crate::app::{App, Message};

#[derive(Default)]
pub struct Transcript {
    pub(super) chat: Vec<ChatMessage>,
    source_indices: Vec<u64>,
    pub(super) cache: HashMap<usize, ChatRenderCacheEntry>,
    pub(super) visible_texts: Vec<Option<String>>,
    copy_hashes: Vec<Option<u64>>,
    markdown: HashMap<u64, Vec<MarkdownBlock>>,
}

impl Transcript {
    pub(super) fn new(messages: Vec<ChatMessage>) -> Self {
        let mut transcript = Self::default();
        for (source_index, mut message) in messages.into_iter().enumerate() {
            let (raw, blocks, visible) = match message.role {
                ChatRole::User if !message.content.trim().is_empty() => {
                    let raw = task_session_visible_text(&message.content);
                    let visible = raw.to_string();
                    (raw, Vec::new(), visible)
                }
                ChatRole::Assistant | ChatRole::Tool => {
                    // Keep the inspector's existing visibility rules before invoking the shared
                    // renderer, including the attachment and clipboard paths.
                    let blocks: Vec<_> = owned_blocks_from_raw(&message.content)
                        .into_iter()
                        .filter(|block| match block {
                            ParsedChatBlock::Text { .. } => message.role == ChatRole::Assistant,
                            ParsedChatBlock::Tool { raw } => tool_name_from_raw(raw).is_some(),
                            ParsedChatBlock::Think { .. } => false,
                        })
                        .collect();
                    let visible = blocks
                        .iter()
                        .filter_map(|block| match block {
                            ParsedChatBlock::Text { content } => normalized_visible_text(content),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    if visible.is_empty()
                        && !blocks.iter().any(|block| matches!(block, ParsedChatBlock::Tool { .. }))
                    {
                        continue;
                    }
                    message.content = blocks
                        .iter()
                        .filter_map(|block| match block {
                            ParsedChatBlock::Text { content } => Some(content.as_str()),
                            ParsedChatBlock::Tool { raw } => Some(raw.as_str()),
                            ParsedChatBlock::Think { .. } => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    message.think_timing.clear();
                    (Cow::Borrowed(message.content.as_str()), blocks, visible)
                }
                _ => continue,
            };
            let hash = hash_chat_content(&visible);
            let entry = build_render_cache_entry_from_blocks(&raw, blocks, &visible, hash, false);
            let index = transcript.chat.len();
            if message.role == ChatRole::Assistant {
                if entry.has_special_blocks {
                    for (text_index, text) in entry.special_text_blocks.iter().enumerate() {
                        transcript
                            .markdown
                            .insert(text_key(index, text_index), parse_markdown_blocks(text));
                    }
                } else {
                    transcript
                        .markdown
                        .insert(text_key(index, 0), parse_markdown_blocks(&entry.display_text));
                }
            }
            transcript.chat.push(message);
            transcript.source_indices.push(source_index as u64);
            transcript.cache.insert(index, entry);
            transcript.visible_texts.push(Some(visible));
            transcript.copy_hashes.push(Some(hash));
        }
        transcript
    }

    pub(super) fn is_empty(&self) -> bool {
        self.chat.is_empty()
    }

    pub(super) fn model(&self) -> Option<&str> {
        self.chat
            .iter()
            .rev()
            .filter_map(|message| message.model.as_deref())
            .map(str::trim)
            .find(|model| !model.is_empty())
    }
}

fn text_key(message_index: usize, text_index: usize) -> u64 {
    ((message_index as u64) << 32) | text_index as u64
}

#[derive(Default)]
pub(super) struct Interaction {
    expanded: HashSet<usize>,
    selection: Option<ChatMarkdownSelection>,
    tools: tools::State,
    empty_text: HashMap<u64, text_editor::Content>,
    empty_tool_text: HashMap<u128, text_editor::Content>,
}

impl Interaction {
    pub(super) fn selected_text(&self) -> Option<&str> {
        self.selection.as_ref().map(|selection| selection.text.as_str())
    }

    pub(super) fn refresh_selection(&mut self, previous: Option<&Transcript>, next: &Transcript) {
        if let Some(selection) = self.selection.as_ref()
            && previous.and_then(|history| history.copy_hashes.get(selection.message_idx))
                != next.copy_hashes.get(selection.message_idx)
        {
            self.selection = None;
        }
    }
}

#[derive(Clone)]
pub enum Action {
    Copy(usize),
    ToggleUser(usize),
    Selection { message_idx: usize, text_idx: usize, text: Option<String> },
    Scrolled(bool),
    Tool(tools::Action),
}

pub(super) fn update(detail: &mut Detail, action: Action) -> Task<Message> {
    match action {
        Action::Copy(index) => {
            let selected = detail
                .interaction
                .selection
                .as_ref()
                .filter(|selection| selection.message_idx == index)
                .map(|selection| selection.text.clone());
            let value = selected
                .or_else(|| detail.history.value.as_ref()?.visible_texts.get(index)?.clone());
            if let Some(value) = value.filter(|text| !text.trim().is_empty()) {
                return Task::done(Message::CopyCode(value));
            }
        }
        Action::ToggleUser(index) => {
            if !detail.interaction.expanded.remove(&index) {
                detail.interaction.expanded.insert(index);
            }
        }
        Action::Selection { message_idx, text_idx, text } => {
            update_markdown_selection(
                &mut detail.interaction.selection,
                Some(detail.id.as_str()),
                detail.id.clone(),
                message_idx,
                text_idx,
                text,
            );
        }
        Action::Scrolled(at_end) => detail.follow_latest = at_end,
        Action::Tool(action) => tools::update(&mut detail.interaction.tools, action),
    }
    Task::none()
}

pub(super) fn view<'a>(
    app: &'a App,
    detail: &'a Detail,
    transcript: &'a Transcript,
    i18n: I18n,
) -> Element<'a, Message> {
    let snapshot = snapshot(app, detail, transcript);
    let mut messages = chat_message_column();
    for (index, row) in transcript.chat.iter().enumerate() {
        let meta = if row.role == ChatRole::Assistant {
            desktop_session::session::active::message_meta_text(
                row.model.as_deref(),
                row.processing_timing.as_ref().and_then(|timing| timing.completed_ms),
            )
            .map(|meta| Cow::Owned(meta.render(i18n)))
        } else {
            None
        };
        messages = messages.push(bubble::message_view_with_runtime(
            &snapshot,
            index,
            row.role,
            &row.content,
            &[],
            row.processing_timing.as_ref(),
            meta,
            &transcript.cache[&index],
            true,
            false,
            None,
        ));
    }

    let id = detail.scroll.clone();
    let content: Element<'_, Message> = conversation_scrollable(messages, id.clone())
        .width(Length::Fill)
        .height(Length::Fill)
        .on_scroll({
            let id = id.clone();
            move |viewport| {
                let max_offset = viewport.content_bounds().height - viewport.bounds().height;
                let at_end = max_offset - viewport.absolute_offset().y < 32.0;
                action_message(&id, Action::Scrolled(at_end))
            }
        })
        .into();
    content.map(move |event| match event {
        Message::ChatMarkdownSelectionChanged { message_idx, text_idx, text, .. } => {
            action_message(&id, Action::Selection { message_idx, text_idx, text })
        }
        event => event,
    })
}

fn action_message(id: &Id, action: Action) -> Message {
    message(Event::Transcript(id.clone(), action))
}

fn snapshot<'a>(
    app: &'a App,
    detail: &'a Detail,
    transcript: &'a Transcript,
) -> MessageViewSnapshot<'a, Message> {
    static EMPTY_KEYS: LazyLock<HashSet<u64>> = LazyLock::new(HashSet::new);

    let selection = detail.interaction.selection.as_ref();
    let text = ToolTextState {
        chat_message_editors: &[],
        chat_special_text_editors: &detail.interaction.empty_text,
        chat_tool_text_editors: &detail.interaction.empty_tool_text,
        chat_think_editors: &detail.interaction.empty_text,
        chat_markdown_block_editors: &detail.interaction.empty_tool_text,
        markdown_selection: selection
            .map(|selection| (selection.message_idx, selection.text.as_str())),
        theme: app.theme(),
    };
    let last_copied_code_hash = app.clipboard_state.last_copied_code_hash;
    MessageViewSnapshot {
        chat: &transcript.chat,
        chat_message_ids: &[],
        chat_render_cache: &transcript.cache,
        chat_visible_text_cache: &transcript.visible_texts,
        chat_copy_hash_cache: &transcript.copy_hashes,
        chat_message_expanded: &detail.interaction.expanded,
        chat_markdown_blocks: &transcript.markdown,
        chat_think_expanded: &EMPTY_KEYS,
        chat_think_collapsed: &EMPTY_KEYS,
        chat_think_hovered_idx: None,
        markdown_selection_text_idx: selection.map(|selection| selection.text_idx),
        text: text.clone(),
        desktop_locale: app.general_settings.desktop_locale,
        dialogue_flow_show_reasoning_summary: false,
        active_session_id: Some(&detail.id),
        read_only: true,
        permission_modal_requests: &[],
        permission_modal_request: None,
        permission_modal_request_id: None,
        is_requesting: false,
        live_processing_elapsed_ms: None,
        recovery_text: None,
        localized_recovery_text: None,
        last_copied_code_hash,
        copied_recently: last_copied_code_hash.is_some_and(|hash| is_recent_copy(app, hash)),
        now_ms: crate::app::time::now_ms(),
        status_animation_frame: app.status_animation_frame,
        links: message_view::workspace_links(app, Some(&detail.id), |index| {
            transcript.source_indices[index]
        }),
        emit: Rc::new(|event| match event {
            ChatAction::CopyChatMessage { message_idx, .. } => {
                action_message(&detail.scroll, Action::Copy(message_idx))
            }
            ChatAction::ToggleUserMessage(index) => {
                action_message(&detail.scroll, Action::ToggleUser(index))
            }
            ChatAction::CopyCode(value) => Message::CopyCode(value),
            _ => Message::None,
        }),
        tools: tools::views(
            app,
            &detail.interaction.tools,
            text,
            Rc::new(|action| action_message(&detail.scroll, Action::Tool(action))),
        ),
        attachments: Rc::new(|index, raw| {
            message_view::attachment_view(app, Some(&detail.id), transcript.source_indices[index], raw)
        }),
    }
}
