use std::collections::VecDeque;

use tui_contracts::presentation::UserMessage;

#[derive(Debug, Default)]
pub struct InputQueueState {
    queued: VecDeque<UserMessage>,
    saved_drafts: Vec<UserMessage>,
}

impl InputQueueState {
    pub fn save_draft(&mut self, draft: UserMessage) {
        self.saved_drafts.push(draft);
    }

    pub fn begin_edit(&mut self, draft: UserMessage) -> Option<UserMessage> {
        let message = self.pop_back()?;
        self.save_draft(draft);
        Some(message)
    }

    pub fn finish_edit(&mut self) -> Option<UserMessage> {
        self.saved_drafts.pop()
    }

    pub fn messages(&self) -> impl Iterator<Item = &UserMessage> {
        self.queued.iter()
    }

    pub fn push(&mut self, message: UserMessage) {
        self.queued.push_back(message);
    }

    pub fn pop(&mut self) -> Option<UserMessage> {
        self.queued.pop_front()
    }

    pub fn pop_back(&mut self) -> Option<UserMessage> {
        self.queued.pop_back()
    }

    pub fn is_empty(&self) -> bool {
        self.queued.is_empty()
    }

    pub fn len(&self) -> usize {
        self.queued.len()
    }
}

#[cfg(test)]
#[path = "input_queue_tests.rs"]
mod tests;
