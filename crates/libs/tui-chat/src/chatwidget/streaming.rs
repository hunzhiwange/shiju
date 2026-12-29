use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StreamKind {
    Thinking,
    Answer,
}

#[derive(Debug, Default)]
pub(super) struct StreamingState {
    kind: Option<StreamKind>,
    text: String,
}

impl ChatWidget {
    pub fn set_collaboration(&mut self, event: V3DisplayEvent, commit: bool) {
        self.transcript.set_collaboration(event, commit);
    }

    pub fn insert_history(&mut self, index: usize, event: V3DisplayEvent) {
        self.transcript.insert_history(index, event);
    }

    pub(super) fn on_thinking_delta(&mut self, turn_id: &str, delta: String) {
        if !self.accept_turn_event(turn_id, "thinking delta") {
            return;
        }
        self.commit_exec_group();
        self.append_stream_delta(StreamKind::Thinking, delta);
    }

    pub(super) fn on_text_delta(&mut self, turn_id: &str, delta: String) {
        if !self.accept_turn_event(turn_id, "text delta") {
            return;
        }
        self.commit_exec_group();
        self.append_stream_delta(StreamKind::Answer, delta);
    }

    fn append_stream_delta(&mut self, kind: StreamKind, delta: String) {
        if self.streaming.kind.is_some_and(|current| current != kind) {
            self.commit_stream_segment();
        }
        self.streaming.kind = Some(kind);
        self.streaming.text.push_str(&delta);
        let event = match kind {
            StreamKind::Thinking => V3DisplayEvent::Thinking { text: self.streaming.text.clone() },
            StreamKind::Answer => {
                V3DisplayEvent::Assistant { markdown: self.streaming.text.clone() }
            }
        };
        self.transcript.set_active_event(Some(event));
        self.transcript.set_live_tail_event(None);
    }

    pub(super) fn commit_stream_segment(&mut self) {
        if self.streaming.kind.take().is_some() {
            if !self.streaming.text.is_empty() {
                self.transcript.commit_active_cell();
            } else {
                self.transcript.set_active_event(None);
            }
            self.streaming.text.clear();
        }
        self.transcript.set_live_tail_event(None);
    }
}
