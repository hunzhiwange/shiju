use std::cell::Cell;

use crossterm::cursor::SetCursorStyle;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use tui_approval::ApprovalOverlay;
use tui_bottom_pane::BottomPane;
#[cfg(test)]
use tui_cells::history_cell::HistoryCell;
use tui_contracts::action::{
    V3Action, V3ApprovalRequest, V3FileSearchMatch, V3FooterData, V3SelectionItem,
    V3UserInputRequest,
};
use tui_contracts::event::{V3DisplayEvent, V3FileDiff};
use tui_render::renderable::Renderable;
use tui_user_input::RequestUserInputOverlay;
use tui_widgets::bottom_pane_view::BottomPaneView;

mod command_lifecycle;
mod constructor;
use tui_exec_state as exec_state;
mod input_submission;
mod interrupts;
mod rendering;
mod selection_overlay;
mod status_surfaces;
mod streaming;
mod tool_lifecycle;
mod turn_lifecycle;

#[cfg(test)]
#[path = "chatwidget/tests/exec_flow.rs"]
mod exec_flow;

#[cfg(test)]
#[path = "chatwidget/tests/status_and_layout.rs"]
mod status_and_layout;

#[cfg(test)]
#[path = "chatwidget/selection_overlay_tests.rs"]
mod selection_overlay_tests;

#[cfg(test)]
#[path = "chatwidget/input_queue_tests.rs"]
mod input_queue_tests;

pub use constructor::ChatWidgetConfig;
pub use tui_contracts::presentation::V3ChatStatus;

use tui_chat_state::{InputQueueState, StatusState};
use tui_contracts::presentation::UserMessage;
use tui_transcript::{TranscriptMouseAction, TranscriptState};

enum ChatOverlay {
    Approval(Box<ApprovalOverlay>),
    UserInput(Box<RequestUserInputOverlay>),
    Selection(Box<selection_overlay::SelectionOverlay>),
}

impl ChatOverlay {
    fn handle_key_event(&mut self, event: KeyEvent) -> V3Action {
        match self {
            Self::Approval(overlay) => overlay.handle_key_event(event),
            Self::UserInput(overlay) => overlay.handle_key_event(event),
            Self::Selection(overlay) => overlay.handle_key_event(event),
        }
    }
}

impl Renderable for ChatOverlay {
    fn render(&self, area: Rect, buf: &mut Buffer) {
        match self {
            Self::Approval(overlay) => overlay.render(area, buf),
            Self::UserInput(overlay) => overlay.render(area, buf),
            Self::Selection(overlay) => overlay.render(area, buf),
        }
    }

    fn desired_height(&self, width: u16) -> u16 {
        match self {
            Self::Approval(overlay) => overlay.desired_height(width),
            Self::UserInput(overlay) => overlay.desired_height(width),
            Self::Selection(overlay) => overlay.desired_height(width),
        }
    }

    fn cursor_pos(&self, area: Rect) -> Option<(u16, u16)> {
        match self {
            Self::Approval(overlay) => overlay.cursor_pos(area),
            Self::UserInput(overlay) => overlay.cursor_pos(area),
            Self::Selection(overlay) => overlay.cursor_pos(area),
        }
    }

    fn cursor_style(&self, area: Rect) -> SetCursorStyle {
        match self {
            Self::Approval(overlay) => overlay.cursor_style(area),
            Self::UserInput(overlay) => overlay.cursor_style(area),
            Self::Selection(overlay) => overlay.cursor_style(area),
        }
    }
}

pub struct ChatWidget {
    bottom_pane: BottomPane,
    transcript: TranscriptState,
    input_queue: InputQueueState,
    status_state: StatusState,
    streaming: streaming::StreamingState,
    turn_lifecycle: turn_lifecycle::TurnLifecycleState,
    exec_state: exec_state::ExecState,
    pending_file_diffs: Vec<V3FileDiff>,
    interrupt_state: interrupts::InterruptState,
    overlay: Option<ChatOverlay>,
    clipboard_lease: Option<tui_clipboard::clipboard_copy::ClipboardLease>,
    last_rendered_width: Cell<Option<u16>>,
}

impl ChatWidget {
    pub fn push_history(&mut self, event: V3DisplayEvent) {
        self.transcript.push_history(event);
    }

    pub fn push_session_header(&mut self, data: tui_cells::V3SessionDisplayData) {
        self.transcript
            .push_cell(Box::new(tui_cells::history_cell::SessionHistoryCell::header(data)));
    }

    pub fn set_session_header(&mut self, data: tui_cells::V3SessionDisplayData) {
        self.transcript.set_session_header(data);
    }

    pub fn set_active_event(&mut self, event: Option<V3DisplayEvent>) {
        self.transcript.set_active_event(event);
    }

    pub fn set_live_tail_event(&mut self, event: Option<V3DisplayEvent>) {
        self.transcript.set_live_tail_event(event);
    }

    pub fn commit_active_cell(&mut self) {
        self.transcript.commit_active_cell();
    }

    pub fn set_footer_data(&mut self, footer_data: V3FooterData) {
        self.status_state.set_task_running(footer_data.is_task_running);
        self.bottom_pane.composer_mut().set_footer_data(footer_data);
    }

    pub fn set_status(&mut self, status: V3ChatStatus) {
        let running = status.is_running();
        self.status_state.set(status);
        self.bottom_pane.composer_mut().set_task_running(running);
    }

    #[must_use]
    pub fn is_status_animating(&self) -> bool {
        let status = self.status_state.current();
        status.is_task_running && status.label.is_some()
    }

    pub fn show_approval(&mut self, request: V3ApprovalRequest) {
        self.overlay = Some(ChatOverlay::Approval(Box::new(ApprovalOverlay::new(request))));
    }

    pub fn show_user_input(&mut self, request: V3UserInputRequest) {
        self.overlay =
            Some(ChatOverlay::UserInput(Box::new(RequestUserInputOverlay::new(request))));
    }

    pub fn show_selection_overlay(
        &mut self,
        surface: impl Into<String>,
        title: impl Into<String>,
        items: Vec<V3SelectionItem>,
    ) {
        self.overlay = Some(ChatOverlay::Selection(Box::new(
            selection_overlay::SelectionOverlay::new(surface, title, items),
        )));
    }

    pub fn selection_surface(&self) -> Option<&str> {
        match self.overlay.as_ref() {
            Some(ChatOverlay::Selection(overlay)) => Some(overlay.surface.as_str()),
            _ => None,
        }
    }

    pub fn set_command_palette_items(&mut self, items: Vec<V3SelectionItem>) {
        self.bottom_pane.set_command_palette_items(items);
    }

    #[must_use]
    pub fn command_palette_visible(&self) -> bool {
        self.bottom_pane.command_palette_visible()
    }

    pub fn search_query(&self) -> Option<&str> {
        self.bottom_pane.search_query()
    }

    pub fn set_agent_matches(
        &mut self,
        query: &str,
        agents: &[tui_contracts::event::CollaborationAgent],
    ) {
        self.bottom_pane.set_agent_matches(query, agents);
    }

    pub fn needs_agent_catalog(&self) -> bool {
        self.bottom_pane.composer().needs_agent_catalog()
    }

    pub fn revalidate_agents(
        &mut self,
        agents: &[tui_contracts::event::CollaborationAgent],
    ) -> bool {
        self.bottom_pane.composer_mut().revalidate_agents(agents)
    }

    pub fn snapshot_message(&self) -> UserMessage {
        self.bottom_pane.composer().snapshot_message()
    }

    pub fn recover_message(&mut self, message: UserMessage) {
        if !self.draft().is_empty() || !self.attachments().is_empty() {
            self.input_queue.save_draft(self.snapshot_message());
        }
        self.restore_message(message);
    }

    pub fn restore_message(&mut self, message: UserMessage) {
        self.bottom_pane.restore_message(message);
    }

    pub fn set_file_search_matches(&mut self, query: &str, matches: Vec<V3FileSearchMatch>) {
        self.bottom_pane.set_file_search_matches(query, matches);
    }

    pub fn set_file_search_error(&mut self, query: &str, message: impl Into<String>) {
        self.bottom_pane.set_file_search_error(query, message.into());
    }

    pub fn clear_overlay(&mut self) {
        self.overlay = None;
    }

    #[must_use]
    pub fn has_overlay(&self) -> bool {
        self.overlay.is_some()
    }

    pub fn handle_key_event(&mut self, event: KeyEvent) -> V3Action {
        self.handle_key_event_with_image_reader(
            event,
            tui_clipboard::clipboard_image::read_clipboard_image_attachment,
        )
    }

    fn handle_key_event_with_image_reader(
        &mut self,
        event: KeyEvent,
        read_image: impl FnOnce() -> Result<tui_contracts::event::V3Attachment, String>,
    ) -> V3Action {
        if let Some(overlay) = self.overlay.as_mut() {
            let is_selection = matches!(overlay, ChatOverlay::Selection(_));
            let rejected_question_id = match overlay {
                ChatOverlay::UserInput(overlay) => Some(overlay.request().id.clone()),
                ChatOverlay::Approval(_) | ChatOverlay::Selection(_) => None,
            };
            let action = overlay.handle_key_event(event);
            if matches!(action, V3Action::Cancel)
                && let Some(request_id) = rejected_question_id
            {
                return V3Action::AnswerUserInput { request_id, answers: Vec::new() };
            }
            if is_selection && matches!(action, V3Action::Select { .. } | V3Action::Cancel) {
                self.overlay = None;
                return if matches!(action, V3Action::Cancel) { V3Action::None } else { action };
            }
            return action;
        }

        if tui_clipboard::clipboard_image::is_image_paste_key(event) {
            return match read_image() {
                Ok(attachment) => self.bottom_pane.add_attachment(attachment),
                Err(message) => {
                    self.transcript.push_history(V3DisplayEvent::Error { message });
                    V3Action::None
                }
            };
        }

        if !self.bottom_pane.file_search_visible()
            && is_edit_queued_message_key(event)
            && self.queued_input_count() > 0
        {
            self.bottom_pane.composer_mut().flush_pending_input();
            if let Some(message) = self.input_queue.begin_edit(self.snapshot_message()) {
                self.bottom_pane.pop_last_queued_input();
                self.restore_message(message);
            }
            return V3Action::None;
        }

        if event.kind == KeyEventKind::Press {
            match (event.code, event.modifiers) {
                (KeyCode::PageUp, _) => {
                    self.transcript.scroll_page(-1);
                    return V3Action::None;
                }
                (KeyCode::PageDown, _) => {
                    self.transcript.scroll_page(1);
                    return V3Action::None;
                }
                (KeyCode::Home, modifiers) if modifiers.contains(KeyModifiers::CONTROL) => {
                    self.transcript.scroll_to_top();
                    return V3Action::None;
                }
                (KeyCode::End, modifiers) if modifiers.contains(KeyModifiers::CONTROL) => {
                    self.transcript.scroll_to_bottom();
                    return V3Action::None;
                }
                _ => {}
            }
        }

        let action = self.bottom_pane.handle_key_event(event);
        if matches!(
            action,
            V3Action::Queue { .. }
                | V3Action::Submit { .. }
                | V3Action::BoundPrompt { .. }
                | V3Action::Cancel
                | V3Action::Interrupt
        ) && let Some(draft) = self.input_queue.finish_edit()
        {
            self.restore_message(draft);
            if matches!(action, V3Action::Cancel | V3Action::Interrupt) {
                return V3Action::None;
            }
        }
        action
    }

    pub fn handle_mouse_event(&mut self, event: MouseEvent) -> V3Action {
        if let TranscriptMouseAction::Copy(text) = self.transcript.handle_mouse_event(event)
            && let Err(error) = self.copy_text(text.as_str())
        {
            self.transcript
                .push_history(V3DisplayEvent::Error { message: format!("复制失败：{error}") });
        }
        V3Action::None
    }

    pub fn copy_text(&mut self, text: &str) -> Result<(), String> {
        let lease = tui_clipboard::clipboard_copy::copy_to_clipboard(text)?;
        self.clipboard_lease = lease;
        Ok(())
    }

    pub fn handle_paste(&mut self, text: String) -> V3Action {
        if let Some(ChatOverlay::Selection(overlay)) = self.overlay.as_mut() {
            overlay.handle_paste(text.as_str());
            return V3Action::None;
        }
        if self.overlay.is_none()
            && let Some(attachment) = tui_clipboard::clipboard_image::image_path_attachment(&text)
        {
            return self.bottom_pane.add_attachment(attachment);
        }
        self.bottom_pane.handle_paste(text)
    }

    pub fn next_paste_flush_deadline(&self) -> Option<std::time::Instant> {
        if self.overlay.is_some() {
            return None;
        }
        self.bottom_pane.composer().next_paste_flush_deadline()
    }

    pub fn flush_paste_burst_if_due(&mut self, now: std::time::Instant) -> bool {
        if self.overlay.is_some() {
            return false;
        }
        self.bottom_pane.flush_paste_burst_if_due(now)
    }

    #[must_use]
    pub fn queued_input_count(&self) -> usize {
        self.input_queue.len()
    }

    pub fn queue_input(
        &mut self,
        text: String,
        attachments: Vec<tui_contracts::event::V3Attachment>,
    ) {
        self.queue_message(UserMessage::new(text, attachments));
    }

    pub fn resume_input_from(&mut self, previous: &mut Self) {
        previous.bottom_pane.composer_mut().flush_pending_input();
        self.restore_message(previous.snapshot_message());
        self.input_queue = std::mem::take(&mut previous.input_queue);
        for message in self.input_queue.messages() {
            self.bottom_pane.push_queued_input(message.text.clone());
        }
    }

    pub fn queue_message(&mut self, message: UserMessage) {
        self.bottom_pane.push_queued_input(message.text.clone());
        self.input_queue.push(message);
    }

    pub fn pop_queued_input(
        &mut self,
    ) -> Option<(String, Vec<tui_contracts::event::V3Attachment>)> {
        let message = self.pop_queued_message()?;
        Some((message.text, message.attachments))
    }

    pub fn pop_queued_message(&mut self) -> Option<UserMessage> {
        let message = self.input_queue.pop()?;
        self.bottom_pane.pop_queued_input();
        Some(message)
    }

    pub fn set_vim_enabled(&mut self, enabled: bool) {
        self.bottom_pane.composer_mut().set_vim_enabled(enabled);
    }

    pub fn is_vim_enabled(&self) -> bool {
        self.bottom_pane.composer().is_vim_enabled()
    }

    #[must_use]
    pub fn draft(&self) -> &str {
        self.bottom_pane.draft()
    }

    pub fn replace_draft(&mut self, text: &str) {
        self.bottom_pane.replace_draft(text);
    }

    pub fn restore_submission(
        &mut self,
        text: &str,
        attachments: Vec<tui_contracts::event::V3Attachment>,
    ) {
        self.bottom_pane.restore_submission(text, attachments);
    }

    pub fn add_attachment(&mut self, attachment: tui_contracts::event::V3Attachment) -> V3Action {
        self.bottom_pane.add_attachment(attachment)
    }

    #[must_use]
    pub fn attachments(&self) -> &[tui_contracts::event::V3Attachment] {
        self.bottom_pane.attachments()
    }

    #[must_use]
    pub fn history_len(&self) -> usize {
        self.transcript.history_len()
    }

    pub fn transcript_revision(&self) -> u64 {
        self.transcript.content_revision()
    }

    #[must_use]
    pub fn transcript_lines(&self, width: u16, include_active: bool) -> Vec<Line<'static>> {
        if include_active {
            self.streaming.sync_answer_for_width(width);
        }
        self.transcript.transcript_lines(width, include_active)
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer) {
        Renderable::render(self, area, buf);
    }

    #[must_use]
    pub fn desired_height(&self, width: u16) -> u16 {
        Renderable::desired_height(self, width)
    }

    #[must_use]
    pub fn cursor_pos(&self, area: Rect) -> Option<(u16, u16)> {
        Renderable::cursor_pos(self, area)
    }

    #[must_use]
    pub fn cursor_style(&self, area: Rect) -> SetCursorStyle {
        Renderable::cursor_style(self, area)
    }
}

fn is_edit_queued_message_key(event: KeyEvent) -> bool {
    event.kind == KeyEventKind::Press
        && matches!(
            (event.code, event.modifiers),
            (KeyCode::Up, KeyModifiers::ALT) | (KeyCode::Left, KeyModifiers::SHIFT)
        )
}

#[cfg(test)]
#[path = "terminal_req_03_tests.rs"]
mod terminal_req_03_tests;
