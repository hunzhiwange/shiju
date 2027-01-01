use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use desktop_chat_tools::tool_text_support::ToolTextState;
use desktop_chat_tools::tools::tool_parse::tool_name_from_raw;
use desktop_chat_view::chat_ui::{ChatMarkdownSelection, update_markdown_selection};
use desktop_chat_view::message_view::{
    ParsedChatBlock,
    markdown::{MarkdownBlock, parse_markdown_blocks},
    parse::{hash_chat_content, owned_blocks_from_raw},
    render_cache::build_render_cache_entry_from_blocks,
    render_snapshot::{Action as ChatAction, MessageViewSnapshot},
    text::task_session_visible_text,
    tool_summaries::normalized_visible_text,
};
use desktop_chat_view::panel::{self, ConversationInput};
use desktop_chat_view::virtualizer::ChatVirtualWindow;
use desktop_chat_view::render_cache::ChatRenderCacheEntry;
use desktop_i18n::I18n;
use iced::widget::{Id, text_editor};
use iced::{Element, Task};
use session_ui_types::{ChatMessage, ChatRole, SessionMessageRecord};

use super::{Detail, Event, message, tools};
use crate::app::components::chat_panel::{message_view, utils::is_recent_copy};
use crate::app::{App, Message};

#[derive(Default)]
pub struct Transcript {
    pub(super) chat: Vec<ChatMessage>,
    source_indices: Vec<u64>,
    pub(super) ids: Vec<Option<String>>,
    metadata: Vec<Option<desktop_i18n::chat::MessageMeta>>,
    live_index: Option<usize>,
    pub(super) cache: HashMap<usize, ChatRenderCacheEntry>,
    pub(super) visible_texts: Vec<Option<String>>,
    copy_hashes: Vec<Option<u64>>,
    markdown: HashMap<u64, Vec<MarkdownBlock>>,
}

impl Transcript {
    #[cfg(test)]
    pub(super) fn new(messages: Vec<ChatMessage>) -> Self {
        Self::from_records(messages.into_iter().enumerate().map(|(idx, message)| {
            SessionMessageRecord { seq_no: idx as u64, message_id: None, message }
        }).collect())
    }

    pub(crate) fn from_records(records: Vec<SessionMessageRecord>) -> Self {
        let mut transcript = Self::default();
        for SessionMessageRecord { seq_no, message_id, message } in records {
            let blocks = owned_blocks_from_raw(&message.content);
            let visible = message.role == ChatRole::System
                || (message.role == ChatRole::User && !message.content.trim().is_empty())
                || (message.role == ChatRole::Assistant && (!message.content.is_empty() || message_id.is_some()))
                || (message.role == ChatRole::Tool && blocks.iter().any(|block| {
                    matches!(block, ParsedChatBlock::Tool { raw } if tool_name_from_raw(raw).is_some())
                }));
            if !visible { continue }
            let index = transcript.chat.len();
            transcript.source_indices.push(seq_no);
            transcript.ids.push(message_id);
            transcript.chat.push(message);
            transcript.visible_texts.push(None);
            transcript.copy_hashes.push(None);
            transcript.metadata.push(None);
            transcript.cache_message(index, blocks);
        }
        transcript
    }

    fn cache_message(&mut self, index: usize, blocks: Vec<ParsedChatBlock>) {
        let message = &self.chat[index];
        let raw = if message.role == ChatRole::User {
            task_session_visible_text(&message.content)
        } else {
            Cow::Borrowed(message.content.as_str())
        };
        let visible = match message.role {
            ChatRole::Assistant | ChatRole::Tool => blocks.iter().filter_map(|block| {
                match block {
                    ParsedChatBlock::Text { content } => normalized_visible_text(content),
                    _ => None,
                }
            }).collect::<Vec<_>>().join("\n\n"),
            _ => raw.to_string(),
        };
        let hash = hash_chat_content(&visible);
        let entry = build_render_cache_entry_from_blocks(&raw, blocks, &visible, hash, false);
        self.markdown.retain(|key, _| (*key >> 32) != index as u64);
        if message.role == ChatRole::Assistant {
            if entry.has_special_blocks {
                for (text_index, text) in entry.special_text_blocks.iter().enumerate() {
                    self.markdown.insert(text_key(index, text_index), parse_markdown_blocks(text));
                }
            } else {
                self.markdown.insert(text_key(index, 0), parse_markdown_blocks(&entry.display_text));
            }
        }
        self.cache.insert(index, entry);
        self.visible_texts[index] = Some(visible);
        self.copy_hashes[index] = Some(hash);
        if message.role == ChatRole::Assistant {
            self.metadata[index] = desktop_session::session::active::message_meta_text(
                message.model.as_deref(),
                message.processing_timing.as_ref().and_then(|timing| timing.completed_ms),
            );
        }
    }

    pub(super) fn with_live(base: Option<&Self>, turn: &super::live::Turn) -> Option<Self> {
        let assistant_id = turn.assistant_id()?;
        if base.is_some_and(|base| base.ids.iter().flatten().any(|id| id == assistant_id)) {
            return None;
        }
        let mut records = base.into_iter().flat_map(|base| {
            base.chat.iter().zip(&base.ids).zip(&base.source_indices).map(
                |((message, id), seq)| SessionMessageRecord {
                    message: message.clone(), message_id: id.clone(), seq_no: *seq,
                },
            )
        }).collect::<Vec<_>>();
        for (message, id) in turn.messages.iter().zip(&turn.ids) {
            if message.role == ChatRole::User {
                if let Some(row) = records.iter_mut().find(|row| {
                    let row_id = row.message_id.as_deref();
                    row_id.is_some() && (row_id == id.as_deref() || row_id == turn.preview_id.as_deref())
                })
                {
                    row.message_id = id.clone();
                    continue;
                }
            }
            let position = if message.role == ChatRole::Assistant {
                let user_id = turn.ids.first().and_then(Option::as_deref);
                records.iter().rposition(|row| row.message.role == ChatRole::User && row.message_id.as_deref() == user_id)
                    .map(|index| index + 1).unwrap_or(records.len())
            } else {
                records.iter().position(|item| item.message_id.as_deref().is_some_and(|id| id.starts_with("pending-")))
                    .unwrap_or(records.len())
            };
            records.insert(position, SessionMessageRecord { seq_no: position as u64, message_id: id.clone(), message: message.clone() });
        }
        let mut view = Self::from_records(records);
        view.live_index = (!turn.finished).then(|| view.ids.iter().position(|id| id.as_deref() == Some(assistant_id))).flatten();
        Some(view)
    }

    pub(super) fn sync_live_tail(&mut self, turn: &super::live::Turn) {
        let Some(assistant_id) = turn.assistant_id() else { return };
        let Some(index) = self.ids.iter().position(|id| id.as_deref() == Some(assistant_id)) else { return };
        let Some(assistant) = turn.messages.last() else { return };
        self.chat[index] = assistant.clone();
        self.live_index = (!turn.finished).then_some(index);
        self.cache_message(index, owned_blocks_from_raw(&assistant.content));
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.chat.is_empty()
    }

    pub(crate) fn follow_live_tail(&mut self) {
        if self.chat.last().is_some_and(|message| message.role == ChatRole::Assistant) {
            self.live_index = self.chat.len().checked_sub(1);
        }
    }

    pub(super) fn from_plan_run(
        chat: &[ChatMessage],
        ids: Vec<Option<String>>,
        running: bool,
    ) -> Self {
        let records = chat
            .iter()
            .cloned()
            .zip(ids.into_iter().chain(std::iter::repeat(None)))
            .enumerate()
            .map(|(index, (message, message_id))| SessionMessageRecord {
                seq_no: index as u64,
                message_id,
                message,
            });
        let mut transcript = Self::from_records(records.collect());
        if running {
            transcript.follow_live_tail();
        }
        transcript
    }

    pub(in crate::app) fn model(&self) -> Option<&str> {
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
pub(crate) struct Interaction {
    expanded: HashSet<usize>,
    think_expanded: HashSet<u64>,
    think_collapsed: HashSet<u64>,
    selection: Option<ChatMarkdownSelection>,
    tools: tools::State,
    empty_text: HashMap<u64, text_editor::Content>,
    empty_tool_text: HashMap<u128, text_editor::Content>,
}

impl Interaction {
    pub(super) fn selected_text(&self) -> Option<&str> {
        self.selection.as_ref().map(|selection| selection.text.as_str())
    }

    pub(crate) fn refresh_selection(&mut self, previous: Option<&Transcript>, next: &Transcript) {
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
    Think(usize, usize, bool),
    Selection { message_idx: usize, text_idx: usize, text: Option<String> },
    Scrolled(bool, f32),
    JumpToBottom,
    Tool(tools::Action),
}

impl Action {
    pub(crate) fn tool_detail_raw(&self) -> Option<&str> {
        match self {
            Self::Tool(tools::Action::OpenDetail(_, _, raw)) => Some(raw),
            _ => None,
        }
    }
}

pub(crate) fn apply_interaction(
    interaction: &mut Interaction,
    session: &str,
    transcript: Option<&Transcript>,
    action: Action,
) -> Task<Message> {
    match action {
        Action::Copy(index) => {
            let selected = interaction.selection
                .as_ref()
                .filter(|selection| selection.message_idx == index)
                .map(|selection| selection.text.clone());
            let value = selected
                .or_else(|| transcript?.visible_texts.get(index)?.clone());
            if let Some(value) = value.filter(|text| !text.trim().is_empty()) {
                return Task::done(Message::CopyCode(value));
            }
        }
        Action::ToggleUser(index) => {
            if !interaction.expanded.remove(&index) {
                interaction.expanded.insert(index);
            }
        }
        Action::Think(message, think, default_expanded) => {
            desktop_session::message::chat::input::interactions::toggle_think(
                &mut interaction.think_expanded, &mut interaction.think_collapsed,
                message, think, default_expanded,
            );
        }
        Action::Selection { message_idx, text_idx, text } => {
            update_markdown_selection(
                &mut interaction.selection,
                Some(session),
                session.to_owned(),
                message_idx,
                text_idx,
                text,
            );
        }
        Action::Tool(action) => tools::update(&mut interaction.tools, action),
        Action::Scrolled(..) | Action::JumpToBottom => {}
    }
    Task::none()
}

pub(super) fn update(detail: &mut Detail, action: Action) -> Task<Message> {
    match action {
        Action::Scrolled(at_end, height) => {
            detail.follow_latest = at_end;
            detail.viewport_height = height;
        }
        Action::JumpToBottom => {
            detail.follow_latest = true;
            return iced::widget::operation::snap_to(
                detail.scroll.clone(),
                iced::widget::scrollable::RelativeOffset::END,
            );
        }
        action => {
            let mut interaction = std::mem::take(&mut detail.interaction);
            let task = apply_interaction(&mut interaction, &detail.id, detail.displayed_history(), action);
            detail.interaction = interaction;
            return task;
        }
    }
    Task::none()
}

pub(super) fn view<'a>(
    app: &'a App,
    detail: &'a Detail,
    transcript: &'a Transcript,
    i18n: I18n,
) -> Element<'a, Message> {
    reading_pane(app, transcript, i18n, ReadingPane {
        session: &detail.id,
        interaction: &detail.interaction,
        scroll: detail.scroll.clone(),
        follow_latest: detail.follow_latest,
        viewport_height: detail.viewport_height,
    }, move |action| action_message(&detail.scroll, action))
}

pub(crate) struct ReadingPane<'a> {
    pub session: &'a str,
    pub interaction: &'a Interaction,
    pub scroll: Id,
    pub follow_latest: bool,
    pub viewport_height: f32,
}

pub(crate) fn reading_pane<'a>(
    app: &'a App,
    transcript: &'a Transcript,
    i18n: I18n,
    pane: ReadingPane<'a>,
    emit: impl Fn(Action) -> Message + 'a,
) -> Element<'a, Message> {
    let emit: Rc<dyn Fn(Action) -> Message + 'a> = Rc::new(emit);
    let snapshot = snapshot(app, pane.session, pane.interaction, transcript, emit.clone());
    let count = transcript.chat.len();
    let content = panel::conversation_window(
        ConversationInput {
            highlighted: None,
            chat: &transcript.chat,
            cache: &transcript.cache,
            metadata: &transcript.metadata,
            timeline: None,
            window: ChatVirtualWindow { render_end_idx: count, visible_end_idx: count, ..Default::default() },
            scroll_id: pane.scroll,
            i18n,
            timezone: app.general_settings.chat_timezone.parse().expect("validated system timezone"),
            requesting: transcript.live_index.is_some(),
            model: transcript.model().unwrap_or_default(),
            width: app.window_size.0,
            dark: crate::app::components::chat_panel::utils::is_dark_theme(&app.theme()),
            reasoning_summary: app.general_settings.dialogue_flow_show_reasoning_summary,
        },
        &snapshot,
        {
            let emit = emit.clone();
            move |viewport| {
                let max_offset = viewport.content_bounds().height - viewport.bounds().height;
                let at_end = max_offset - viewport.absolute_offset().y < 32.0;
                emit(Action::Scrolled(at_end, viewport.bounds().height))
            }
        },
    );
    let jump = panel::conversation_jump_button(
        pane.follow_latest,
        pane.viewport_height,
        emit(Action::JumpToBottom),
    );
    let empty = || iced::widget::Space::new().into();
    panel::conversation_body(content, empty(), jump, empty()).map(move |event| match event {
        Message::ChatMarkdownSelectionChanged { message_idx, text_idx, text, .. } => {
            emit(Action::Selection { message_idx, text_idx, text: text.map(|value| *value) })
        }
        event => event,
    })
}

fn action_message(id: &Id, action: Action) -> Message {
    message(Event::Transcript(id.clone(), action))
}

fn snapshot<'a>(
    app: &'a App,
    session: &'a str,
    interaction: &'a Interaction,
    transcript: &'a Transcript,
    emit: Rc<dyn Fn(Action) -> Message + 'a>,
) -> MessageViewSnapshot<'a, Message> {
    let selection = interaction.selection.as_ref();
    let text = ToolTextState {
        chat_message_editors: &[],
        chat_special_text_editors: &interaction.empty_text,
        chat_tool_text_editors: &interaction.empty_tool_text,
        chat_think_editors: &interaction.empty_text,
        chat_markdown_block_editors: &interaction.empty_tool_text,
        markdown_selection: selection
            .map(|selection| (selection.message_idx, selection.text.as_str())),
        theme: app.theme(),
    };
    let last_copied_code_hash = app.clipboard_state.last_copied_code_hash;
    let emit_message = emit.clone();
    MessageViewSnapshot {
        user_references: None,
        collaboration: None,
        knowledge: None,
        changes: None,
        chat: &transcript.chat,
        chat_message_ids: &transcript.ids,
        chat_render_cache: &transcript.cache,
        chat_visible_text_cache: &transcript.visible_texts,
        chat_copy_hash_cache: &transcript.copy_hashes,
        chat_message_expanded: &interaction.expanded,
        chat_markdown_blocks: &transcript.markdown,
        chat_think_expanded: &interaction.think_expanded,
        chat_think_collapsed: &interaction.think_collapsed,
        chat_think_hovered_idx: None,
        markdown_selection_text_idx: selection.map(|selection| selection.text_idx),
        text: text.clone(),
        desktop_locale: app.general_settings.desktop_locale,
        dialogue_flow_show_reasoning_summary: app.general_settings.dialogue_flow_show_reasoning_summary,
        active_session_id: Some(session),
        read_only: true,
        supports_fork_and_reset: false,
        permission_modal_requests: &[],
        permission_modal_request: None,
        permission_modal_request_id: None,
        is_requesting: transcript.live_index.is_some(),
        live_assistant_index: transcript.live_index,
        live_processing_elapsed_ms: transcript.live_index.and_then(|index| {
            transcript.chat[index].processing_timing.as_ref().map(|timing| {
                crate::app::time::now_ms().saturating_sub(timing.started_ms)
            })
        }),
        recovery_text: None,
        localized_recovery_text: None,
        last_copied_code_hash,
        copied_recently: last_copied_code_hash.is_some_and(|hash| is_recent_copy(app, hash)),
        now_ms: crate::app::time::now_ms(),
        status_animation_frame: app.status_animation_frame,
        links: message_view::workspace_links(app, Some(session), move |index| {
            transcript.source_indices[index]
        }),
        emit: Rc::new(move |event| match event {
            ChatAction::CopyChatMessage { message_idx, .. } => {
                emit_message(Action::Copy(message_idx))
            }
            ChatAction::ToggleUserMessage(index) => {
                emit_message(Action::ToggleUser(index))
            }
            ChatAction::Think(desktop_chat_view::message_view::think_block::Message::ToggleThink(message, index, expanded)) => {
                emit_message(Action::Think(message, index, expanded))
            }
            #[cfg(not(target_arch = "wasm32"))]
            ChatAction::ExportDiagram(export) => Message::ChatImagePreview(Box::new(
                crate::app::chat_image_preview::Event::ExportDiagram(export),
            )),
            ChatAction::CopyCode(value) => Message::CopyCode(value),
            _ => Message::None,
        }),
        tools: tools::views(
            app,
            &interaction.tools,
            text,
            Rc::new(move |action| emit(Action::Tool(action))),
        ),
        attachments: Rc::new(move |index, raw| {
            message_view::attachment_view(app, Some(session), transcript.source_indices[index], raw)
        }),
    }
}
