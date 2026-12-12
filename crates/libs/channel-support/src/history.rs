use model_types::ChatMessage;
use std::collections::HashMap;
use std::sync::Mutex;

pub fn clear_sender_history(histories: &Mutex<HashMap<String, Vec<ChatMessage>>>, sender_key: &str) {
    histories.lock().unwrap_or_else(|e| e.into_inner()).remove(sender_key);
}

pub fn append_sender_turn(histories: &Mutex<HashMap<String, Vec<ChatMessage>>>, sender_key: &str, turn: ChatMessage) {
    let mut histories = histories.lock().unwrap_or_else(|e| e.into_inner());
    histories.entry(sender_key.to_string()).or_default().push(turn);
}

pub fn rollback_orphan_user_turn(
    histories: &Mutex<HashMap<String, Vec<ChatMessage>>>,
    sender_key: &str,
    expected_content: &str,
) -> bool {
    let mut histories = histories.lock().unwrap_or_else(|e| e.into_inner());
    let Some(turns) = histories.get_mut(sender_key) else {
        return false;
    };

    let should_pop =
        turns.last().is_some_and(|turn| turn.role == "user" && turn.content == expected_content);
    if !should_pop {
        return false;
    }

    turns.pop();
    if turns.is_empty() {
        histories.remove(sender_key);
    }
    true
}

use crate::scope::ChannelChatScope;

pub fn conversation_memory_key(msg: &channel_types::ChannelMessage, tenant: vw_api_transport::id::TenantScope) -> String {
    serde_json::to_string(&(ChannelChatScope::from_message(msg, tenant), &msg.id))
        .expect("channel memory identity contains only serializable fields")
}

pub fn conversation_history_key(msg: &channel_types::ChannelMessage, tenant: vw_api_transport::id::TenantScope) -> String {
    serde_json::to_string(&ChannelChatScope::from_message(msg, tenant))
        .expect("channel identity contains only serializable fields")
}
