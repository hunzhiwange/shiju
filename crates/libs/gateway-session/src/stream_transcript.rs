use anyhow::{Result, ensure};
use session_engine::processor_events::StreamEvent;
use session_port::CompactionPhase;
use session_ui_types::{
    COMPACTION_CANCELLED_TEXT, COMPACTION_COMPLETED_TEXT, COMPACTION_FAILED_TEXT,
    COMPACTION_STARTED_TEXT, ChatMessage, ChatRole, ChatSession, TODO_CONTINUATION_TEXT,
};

use super::StreamTurnMessageIds;

#[derive(Debug, Default)]
pub(super) struct StreamTranscript {
    notices: Vec<(usize, &'static str)>,
    pending_compaction: Option<usize>,
    failure: Option<String>,
}

impl StreamTranscript {
    pub(super) fn record(&mut self, event: &StreamEvent, text_offset: usize) {
        match event {
            StreamEvent::TodoContinuation => {
                self.notices.push((text_offset, TODO_CONTINUATION_TEXT))
            }
            StreamEvent::Compaction { phase: CompactionPhase::Started } => {
                self.pending_compaction = Some(self.notices.len());
                self.notices.push((text_offset, COMPACTION_STARTED_TEXT));
            }
            StreamEvent::Compaction { phase: CompactionPhase::Completed } => {
                if let Some(index) = self.pending_compaction.take() {
                    self.notices[index].1 = COMPACTION_COMPLETED_TEXT;
                } else {
                    self.notices.push((text_offset, COMPACTION_COMPLETED_TEXT));
                }
            }
            StreamEvent::Error(error) if error == "cancelled" => {
                self.settle_compaction(COMPACTION_CANCELLED_TEXT);
            }
            StreamEvent::Error(error) => {
                self.settle_compaction(COMPACTION_FAILED_TEXT);
                self.failure = Some(transcript_error(error));
            }
            StreamEvent::Done(_) => self.settle_compaction(COMPACTION_FAILED_TEXT),
            _ => {}
        }
    }

    fn settle_compaction(&mut self, content: &'static str) {
        if let Some(index) = self.pending_compaction.take() {
            self.notices[index].1 = content;
        }
    }

    pub(super) fn append_turn(
        &self,
        session: &mut ChatSession,
        ids: &StreamTurnMessageIds,
        query: &str,
        assistant: ChatMessage,
    ) -> Result<bool> {
        ensure!(ids.user_id != ids.assistant_id, "stream turn message IDs must be distinct");
        let user = session.message_ids.iter().position(|id| id.as_ref() == Some(&ids.user_id));
        let existing_assistant =
            session.message_ids.iter().position(|id| id.as_ref() == Some(&ids.assistant_id));
        if let Some(index) = user {
            ensure!(
                session.messages.get(index).is_some_and(|message| message.role == ChatRole::User),
                "stream turn parent ID does not identify a user message"
            );
        }
        if let Some(index) = existing_assistant {
            ensure!(
                user.is_some_and(|user| user < index)
                    && session
                        .messages
                        .get(index)
                        .is_some_and(|message| message.role == ChatRole::Assistant),
                "stream assistant ID does not identify a reply to its parent"
            );
            return Ok(false);
        }
        ensure!(ids.append_user == user.is_none(), "stream turn has an inconsistent parent ID");
        if let Some(index) = user {
            ensure!(
                session.messages[index + 1..].iter().all(|message| message.role != ChatRole::User),
                "session continuation parent is no longer the latest user message"
            );
        }

        session.message_ids.resize(session.messages.len(), None);
        if ids.append_user {
            session.messages.push(transcript_message(ChatRole::User, query.to_owned()));
            session.message_ids.push(Some(ids.user_id.clone()));
        }
        let mut assistant_index = session.messages.len();
        let mut text_start = 0;
        for &(offset, notice) in &self.notices {
            if offset > text_start || session.messages.len() == assistant_index {
                assistant_index = session.messages.len();
                session
                    .messages
                    .push(assistant_fragment(&assistant, &assistant.content[text_start..offset]));
            }
            session.messages.push(transcript_message(ChatRole::System, notice.into()));
            text_start = offset;
        }
        if text_start < assistant.content.len() || self.notices.is_empty() {
            assistant_index = session.messages.len();
            session.messages.push(assistant_fragment(&assistant, &assistant.content[text_start..]));
        }

        let final_assistant = &mut session.messages[assistant_index];
        final_assistant.processing_timing = assistant.processing_timing;
        if let Some(error) = &self.failure {
            if final_assistant.content.trim().is_empty() {
                final_assistant.content.clone_from(error);
            } else if final_assistant.content != *error {
                session.messages.push(transcript_message(ChatRole::System, error.clone()));
            }
        }
        session.message_ids.resize(session.messages.len(), None);
        session.message_ids[assistant_index] = Some(ids.assistant_id.clone());
        Ok(true)
    }

    pub(super) fn build_appended_records(
        &self,
        start_seq_no: u64,
        ids: &StreamTurnMessageIds,
        query: &str,
        assistant: ChatMessage,
    ) -> Result<Vec<session_ui_types::SessionMessageRecord>> {
        ensure!(ids.user_id != ids.assistant_id, "stream turn message IDs must be distinct");
        ensure!(ids.append_user, "incremental delta append requires a new user message");
        let mut messages = Vec::new();
        let mut message_ids: Vec<Option<String>> = Vec::new();
        messages.push(transcript_message(ChatRole::User, query.to_owned()));
        message_ids.push(Some(ids.user_id.clone()));

        let mut assistant_index = messages.len();
        let mut text_start = 0;
        for &(offset, notice) in &self.notices {
            if offset > text_start || messages.len() == assistant_index {
                assistant_index = messages.len();
                messages
                    .push(assistant_fragment(&assistant, &assistant.content[text_start..offset]));
            }
            messages.push(transcript_message(ChatRole::System, notice.into()));
            text_start = offset;
        }
        if text_start < assistant.content.len() || self.notices.is_empty() {
            assistant_index = messages.len();
            messages.push(assistant_fragment(&assistant, &assistant.content[text_start..]));
        }

        let final_assistant = &mut messages[assistant_index];
        final_assistant.processing_timing = assistant.processing_timing;
        if let Some(error) = &self.failure {
            if final_assistant.content.trim().is_empty() {
                final_assistant.content.clone_from(error);
            } else if final_assistant.content != *error {
                messages.push(transcript_message(ChatRole::System, error.clone()));
            }
        }
        message_ids.resize(messages.len(), None);
        message_ids[assistant_index] = Some(ids.assistant_id.clone());

        let mut records = Vec::with_capacity(messages.len());
        for (offset, (message, message_id)) in messages.into_iter().zip(message_ids).enumerate() {
            let seq_no = start_seq_no
                .checked_add(u64::try_from(offset)?)
                .ok_or_else(|| anyhow::anyhow!("session message seq_no overflow"))?;
            records.push(session_ui_types::SessionMessageRecord { seq_no, message_id, message });
        }
        Ok(records)
    }
}

fn transcript_error(error: &str) -> String {
    use session_engine::message::AssistantError;

    match serde_json::from_str::<AssistantError>(error) {
        Ok(
            AssistantError::ProviderAuthError { message, .. }
            | AssistantError::MessageAbortedError { message }
            | AssistantError::ContextOverflowError { message, .. }
            | AssistantError::APIError { message, .. }
            | AssistantError::Unknown { message },
        ) => message,
        Ok(AssistantError::MessageOutputLengthError) => "Model output length exceeded".into(),
        Err(_) => error.to_owned(),
    }
}

fn transcript_message(role: ChatRole, content: String) -> ChatMessage {
    ChatMessage { role, content, model: None, think_timing: Vec::new(), processing_timing: None }
}

fn assistant_fragment(assistant: &ChatMessage, content: &str) -> ChatMessage {
    ChatMessage {
        model: assistant.model.clone(),
        ..transcript_message(ChatRole::Assistant, content.to_owned())
    }
}

#[cfg(test)]
#[path = "stream_transcript_tests.rs"]
mod tests;

#[derive(Debug, Default, Clone)]
pub(super) struct KnowledgeHistory {
    sources: Vec<vw_api_chat::chat::KnowledgeSourceDto>,
    status: Option<vw_api_chat::chat::KnowledgeRetrievalStatus>,
}

impl StreamTurnMessageIds {
    pub(crate) fn accept_knowledge(&mut self, event: &StreamEvent) -> bool {
        match event {
            StreamEvent::KnowledgeSources(update) if update.message_id.0 == self.assistant_id => {
                let previous = &self.knowledge.sources;
                if update.sources.len() <= previous.len() || !update.sources.starts_with(previous) {
                    return false;
                }
                self.knowledge.sources.clone_from(&update.sources);
                true
            }
            StreamEvent::KnowledgeRetrieval(update) if update.message_id.0 == self.assistant_id => {
                if self.knowledge.status.as_ref() == Some(&update.status) {
                    return false;
                }
                self.knowledge.status = Some(update.status.clone());
                true
            }
            _ => false,
        }
    }

    pub(crate) fn knowledge_metadata(&self) -> Option<serde_json::Map<String, serde_json::Value>> {
        let mut metadata = serde_json::Map::new();
        if !self.knowledge.sources.is_empty() {
            // Titles are visible during this authorized turn only. Resolve again on navigation.
            let mut sources = self.knowledge.sources.clone();
            for source in &mut sources {
                source.title.clear();
            }
            metadata.insert("knowledge_sources".into(), serde_json::json!(sources));
        }
        if let Some(status) = &self.knowledge.status {
            metadata.insert("knowledge_retrieval".into(), serde_json::json!(status));
        }
        (!metadata.is_empty()).then_some(metadata)
    }
}
