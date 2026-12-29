use super::editor::{EditorCommand, EditorState, PromptMotion, apply_editor_command, grapheme_count};
use super::paste::PromptAttachment;
use super::vim::VimMode;

use super::session_mode::SessionExecutionSnapshot;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PromptMode {
    #[default]
    Compose,
    SlashCommand,
    Bash,
    Search,
    QuestionReply,
    TodoEdit,
    CommandPalette,
    Busy,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PromptCursor {
    pub char_index: usize,
    pub preferred_column: Option<usize>,
}

impl PromptCursor {
    pub(crate) fn at_end(value: &str) -> Self {
        Self { char_index: grapheme_count(value), preferred_column: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PromptHistoryState {
    pub entries: Vec<String>,
    pub selected_index: Option<usize>,
    pub draft: Option<String>,
}

impl PromptHistoryState {
    pub fn push(&mut self, entry: impl Into<String>) {
        let entry = entry.into();
        let normalized = entry.trim();
        if normalized.is_empty() {
            self.reset_navigation();
            return;
        }
        if is_sensitive_history_entry(normalized) {
            self.reset_navigation();
            return;
        }

        self.entries.retain(|entry| entry != normalized);
        self.entries.push(normalized.to_string());
        self.reset_navigation();
    }

    pub(crate) fn select_previous(&mut self, current_value: &str) -> Option<String> {
        if self.entries.is_empty() {
            return None;
        }

        let next_index = match self.selected_index {
            Some(index) => index.saturating_sub(1),
            None => {
                self.draft = Some(current_value.to_string());
                self.entries.len().saturating_sub(1)
            }
        };
        self.selected_index = Some(next_index);
        self.entries.get(next_index).cloned()
    }

    pub(crate) fn select_next(&mut self) -> Option<String> {
        let selected_index = self.selected_index?;
        if selected_index + 1 < self.entries.len() {
            let next_index = selected_index + 1;
            self.selected_index = Some(next_index);
            return self.entries.get(next_index).cloned();
        }

        self.selected_index = None;
        Some(self.draft.take().unwrap_or_default())
    }

    pub(crate) fn reset_navigation(&mut self) {
        self.selected_index = None;
        self.draft = None;
    }
}

fn is_sensitive_history_entry(entry: &str) -> bool {
    let normalized = entry.to_ascii_lowercase();
    [
        "api_key",
        "api-key",
        "password",
        "passwd",
        "secret=",
        "token=",
        "authorization:",
        "/deny ",
        "拒绝原因",
    ]
    .iter()
    .any(|marker| normalized.contains(marker))
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum QueuedPromptCommandKind {
    #[default]
    Submit,
    SlashCommand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum QueuedPromptPriority {
    Now,
    NextTool,
    #[default]
    EndTurn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QueuedPromptSource {
    #[default]
    User,
    Recovered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueDrainBoundary {
    Immediate,
    Tool,
    Turn,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QueuedPromptCommand {
    pub raw: String,
    pub kind: QueuedPromptCommandKind,
    pub enqueued_ms: Option<u64>,
    pub priority: QueuedPromptPriority,
    pub source: QueuedPromptSource,
    pub session_id: Option<String>,
    pub attachments: Vec<PromptAttachment>,
    pub execution: Box<SessionExecutionSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptSubmission {
    /// Explicit /collab with bound agents requests ordered direct delegation.
    pub explicit_collaboration: bool,
    pub mentions: Vec<vw_tui::CollaborationMention>,
    pub stream_id: Option<u64>,
    pub session_id: Option<String>,
    pub text: String,
    pub attachments: Vec<PromptAttachment>,
    pub root: Option<String>,
    pub model: Option<String>,
    pub execution: Box<SessionExecutionSnapshot>,
    pub history_len: usize,
    pub status: PromptSubmissionStatus,
}

impl PromptSubmission {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            explicit_collaboration: false,
            mentions: Vec::new(),
            stream_id: None,
            session_id: None,
            text: text.into(),
            attachments: Vec::new(),
            root: None,
            model: None,
            execution: Box::new(SessionExecutionSnapshot::default()),
            history_len: 0,
            status: PromptSubmissionStatus::Pending,
        }
    }

    pub fn with_stream_id(mut self, stream_id: u64) -> Self {
        self.stream_id = Some(stream_id);
        self
    }

    pub fn with_session_id(mut self, session_id: impl Into<String>) -> Self {
        self.session_id = Some(session_id.into());
        self
    }

    pub fn with_root(mut self, root: impl Into<String>) -> Self {
        self.root = Some(root.into());
        self
    }

    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    pub fn with_attachments(mut self, attachments: Vec<PromptAttachment>) -> Self {
        self.attachments = attachments;
        self
    }

    pub fn with_history_len(mut self, history_len: usize) -> Self {
        self.history_len = history_len;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PromptSubmissionStatus {
    #[default]
    Pending,
    Streaming,
    Done {
        finish_reason: Option<String>,
    },
    Cancelled {
        reason: Option<String>,
    },
    TimedOut {
        message: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PromptState {
    pub value: String,
    pub cursor: PromptCursor,
    pub history: PromptHistoryState,
    pub selected_suggestion_index: Option<usize>,
    pub queued_commands: Vec<QueuedPromptCommand>,
    pub mode: PromptMode,
    pub active_submission: Option<PromptSubmission>,
    pub last_submission: Option<PromptSubmission>,
    pub editor: EditorState,
    pub completion_hidden: bool,
    pub attachments: Vec<PromptAttachment>,
    pub focused_attachment: Option<usize>,
    pub next_attachment_id: usize,
    pub vim_mode: VimMode,
    pub stashed_draft: Option<String>,
}

impl PromptState {
    pub fn new(value: impl Into<String>) -> Self {
        let value = value.into();
        Self { cursor: PromptCursor::at_end(&value), value, ..Self::default() }
    }

    pub fn set_value(&mut self, value: impl Into<String>) {
        self.value = value.into();
        self.cursor = PromptCursor::at_end(&self.value);
        self.editor = EditorState::default();
        self.completion_hidden = false;
        self.selected_suggestion_index = None;
        self.history.reset_navigation();
        self.refresh_mode_from_value();
    }

    pub fn insert_text(&mut self, text: &str) {
        self.selected_suggestion_index = None;
        self.completion_hidden = false;
        self.history.reset_navigation();
        apply_editor_command(self, EditorCommand::Insert(text.to_string()));
        self.refresh_mode_from_value();
    }

    pub fn backspace(&mut self) {
        self.selected_suggestion_index = None;
        self.completion_hidden = false;
        self.history.reset_navigation();
        apply_editor_command(self, EditorCommand::Backspace);
        self.refresh_mode_from_value();
    }

    pub fn delete(&mut self) {
        self.selected_suggestion_index = None;
        self.completion_hidden = false;
        self.history.reset_navigation();
        apply_editor_command(self, EditorCommand::Delete);
        self.refresh_mode_from_value();
    }

    pub fn set_selected_suggestion_index(&mut self, selected_index: Option<usize>) {
        self.selected_suggestion_index = selected_index;
    }

    pub fn move_cursor(&mut self, motion: PromptMotion) -> bool {
        apply_editor_command(self, EditorCommand::Move { motion, select: false })
    }

    pub fn select_previous_history(&mut self) -> bool {
        let Some(value) = self.history.select_previous(&self.value) else {
            return false;
        };

        self.replace_value_from_history(value);
        true
    }

    pub fn select_next_history(&mut self) -> bool {
        let Some(value) = self.history.select_next() else {
            return false;
        };

        self.replace_value_from_history(value);
        true
    }

    pub fn start_submission(&mut self, mut submission: PromptSubmission) {
        // The widget history owns the original command and structured bindings.
        // Plain history cannot reconstruct them safely.
        if !submission.explicit_collaboration && submission.mentions.is_empty() {
            self.history.push(submission.text.clone());
        }
        submission.status = PromptSubmissionStatus::Streaming;
        self.value.clear();
        self.cursor = PromptCursor::default();
        self.selected_suggestion_index = None;
        self.mode = PromptMode::Busy;
        self.active_submission = Some(submission);
    }

    pub fn finish_submission(&mut self, status: PromptSubmissionStatus) {
        if let Some(mut submission) = self.active_submission.take() {
            submission.status = status;
            self.last_submission = Some(submission);
        }
        self.selected_suggestion_index = None;
        self.mode = PromptMode::Compose;
    }

    pub fn queue_command(&mut self, command: QueuedPromptCommand) {
        let insert_at = self
            .queued_commands
            .iter()
            .position(|queued| queued.priority > command.priority)
            .unwrap_or(self.queued_commands.len());
        self.queued_commands.insert(insert_at, command);
    }

    pub fn is_busy(&self) -> bool {
        matches!(self.mode, PromptMode::Busy)
    }

    fn replace_value_from_history(&mut self, value: String) {
        self.value = value;
        self.cursor = PromptCursor::at_end(&self.value);
        self.editor = EditorState::default();
        self.selected_suggestion_index = None;
        self.refresh_mode_from_value();
    }

    fn refresh_mode_from_value(&mut self) {
        match self.mode {
            PromptMode::Compose | PromptMode::SlashCommand | PromptMode::Bash => {
                self.mode = if self.value.starts_with('!') {
                    PromptMode::Bash
                } else if self.value.trim_start().starts_with('/') {
                    PromptMode::SlashCommand
                } else {
                    PromptMode::Compose
                };
            }
            PromptMode::Busy
            | PromptMode::Search
            | PromptMode::QuestionReply
            | PromptMode::TodoEdit
            | PromptMode::CommandPalette => {}
        }
    }
}
