use std::collections::VecDeque;

use tui_contracts::presentation::UserMessage;

#[derive(Debug, Default)]
pub struct InputQueueState {
    queued: VecDeque<UserMessage>,
}

impl InputQueueState {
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
