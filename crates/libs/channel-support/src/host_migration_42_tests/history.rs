use crate::history::*;
use model_types::ChatMessage;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[test]
fn normalize_cached_turns_merges_unexpected_roles_and_skips_system() {
    let turns = vec![
        ChatMessage::system("ignored"),
        ChatMessage::user("one"),
        ChatMessage::user("two"),
        ChatMessage::assistant("answer"),
        ChatMessage::assistant("more"),
        ChatMessage::user("three"),
    ];

    let normalized = normalize_cached_channel_turns(turns);

    assert_eq!(normalized.len(), 3);
    assert_eq!(normalized[0].role, "user");
    assert_eq!(normalized[0].content, "one\n\ntwo");
    assert_eq!(normalized[1].role, "assistant");
    assert_eq!(normalized[1].content, "answer\n\nmore");
    assert_eq!(normalized[2].content, "three");
}

#[test]
fn normalize_cached_turns_drops_orphan_leading_roles_and_merges_without_separator_for_empty_last() {
    let turns = vec![
        ChatMessage::assistant("orphan"),
        ChatMessage::tool("ignored"),
        ChatMessage::user(""),
        ChatMessage::user("late"),
        ChatMessage::user(""),
        ChatMessage::assistant(""),
        ChatMessage::assistant("tail"),
    ];

    let normalized = normalize_cached_channel_turns(turns);

    assert_eq!(normalized.len(), 2);
    assert_eq!(normalized[0].role, "user");
    assert_eq!(normalized[0].content, "late");
    assert_eq!(normalized[1].role, "assistant");
    assert_eq!(normalized[1].content, "tail");
}

#[test]
fn append_sender_turn_preserves_complete_history() {
    let ctx = Arc::new(Mutex::new(HashMap::new()));

    for idx in 0..53 {
        append_sender_turn(&ctx, "sender", ChatMessage::user(format!("turn-{idx}")));
    }

    let histories = ctx.lock().unwrap();
    let turns = histories.get("sender").expect("history should exist");
    assert_eq!(turns.len(), 53);
    assert_eq!(turns.first().expect("first turn").content, "turn-0");
}

#[test]
fn clear_sender_history_removes_existing_key_and_ignores_missing_key() {
    let ctx = Arc::new(Mutex::new(HashMap::new()));
    append_sender_turn(&ctx, "sender", ChatMessage::user("hello"));

    clear_sender_history(&ctx, "missing");
    assert!(ctx.lock().unwrap().contains_key("sender"));

    clear_sender_history(&ctx, "sender");
    assert!(!ctx.lock().unwrap().contains_key("sender"));
}

#[test]
fn history_operations_recover_from_poisoned_history_lock() {
    let ctx = Arc::new(Mutex::new(HashMap::new()));
    let histories = Arc::clone(&ctx);
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _guard = histories.lock().unwrap();
        panic!("poison history lock");
    }));

    clear_sender_history(&ctx, "missing");
    append_sender_turn(&ctx, "sender", ChatMessage::user("hello"));
    assert!(rollback_orphan_user_turn(&ctx, "sender", "hello"));
    assert!(
        !ctx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key("sender")
    );
}

#[test]
fn rollback_orphan_user_turn_only_removes_matching_last_user_turn() {
    let ctx = Arc::new(Mutex::new(HashMap::new()));

    assert!(!rollback_orphan_user_turn(&ctx, "sender", "hello"));

    append_sender_turn(&ctx, "sender", ChatMessage::user("hello"));
    append_sender_turn(&ctx, "sender", ChatMessage::assistant("reply"));
    assert!(!rollback_orphan_user_turn(&ctx, "sender", "hello"));

    append_sender_turn(&ctx, "sender", ChatMessage::user("latest"));
    assert!(!rollback_orphan_user_turn(&ctx, "sender", "other"));
    assert!(rollback_orphan_user_turn(&ctx, "sender", "latest"));

    let histories = ctx.lock().unwrap();
    assert_eq!(histories["sender"].last().expect("last turn").role, "assistant");
}

#[test]
fn rollback_orphan_user_turn_removes_empty_history_entry() {
    let ctx = Arc::new(Mutex::new(HashMap::new()));
    append_sender_turn(&ctx, "sender", ChatMessage::user("only"));

    assert!(rollback_orphan_user_turn(&ctx, "sender", "only"));
    assert!(!ctx.lock().unwrap().contains_key("sender"));
}

#[cfg(test)]
fn normalize_cached_channel_turns(turns: Vec<ChatMessage>) -> Vec<ChatMessage> {
    let mut normalized = Vec::with_capacity(turns.len());
    let mut expecting_user = true;

    for turn in turns {
        match (expecting_user, turn.role.as_str()) {
            (true, "user") => {
                normalized.push(turn);
                expecting_user = false;
            }
            (false, "assistant") => {
                normalized.push(turn);
                expecting_user = true;
            }
            (false, "user") | (true, "assistant") => {
                if let Some(last_turn) = normalized.last_mut()
                    && !turn.content.is_empty() {
                        if !last_turn.content.is_empty() {
                            last_turn.content.push_str("\n\n");
                        }
                        last_turn.content.push_str(&turn.content);
                    }
            }
            _ => {}
        }
    }

    normalized
}
