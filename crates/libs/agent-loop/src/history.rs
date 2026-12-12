use model_types::ChatMessage;
use std::fmt::Write;

pub fn trim_history(history: &mut Vec<ChatMessage>, max_history: usize) {
    let has_system = history.first().is_some_and(|m| m.role == "system");

    let non_system_count = if has_system { history.len() - 1 } else { history.len() };

    if non_system_count <= max_history {
        return;
    }

    let start = if has_system { 1 } else { 0 };

    let to_remove = non_system_count - max_history;

    history.drain(start..start + to_remove);
}

pub fn build_compaction_transcript(messages: &[ChatMessage]) -> String {
    let mut transcript = String::new();

    for msg in messages {
        let role = msg.role.to_uppercase();
        let _ = writeln!(transcript, "{role}: {}", msg.content.trim());
    }

    transcript
}

pub fn apply_compaction_summary(
    history: &mut Vec<ChatMessage>,
    start: usize,
    compact_end: usize,
    summary: &str,
) {
    let summary_msg = ChatMessage::assistant(format!("[Compaction summary]\n{}", summary.trim()));

    history.splice(start..compact_end, std::iter::once(summary_msg));
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod history_tests;
