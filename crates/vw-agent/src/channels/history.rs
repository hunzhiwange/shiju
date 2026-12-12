use super::*;

pub(crate) fn conversation_memory_key(msg: &traits::ChannelMessage) -> String {
    channel_support::history::conversation_memory_key(msg, crate::session::ui_store::current_tenant_scope())
}

pub(crate) fn conversation_history_key(msg: &traits::ChannelMessage) -> String {
    channel_support::history::conversation_history_key(msg, crate::session::ui_store::current_tenant_scope())
}

pub(crate) fn interruption_scope_key(msg: &traits::ChannelMessage) -> String {
    conversation_history_key(msg)
}

pub(crate) fn clear_sender_history(ctx: &ChannelRuntimeContext, sender_key: &str) {
    channel_support::history::clear_sender_history(&ctx.conversation_histories, sender_key)
}

pub(crate) fn append_sender_turn(ctx: &ChannelRuntimeContext, sender_key: &str, turn: ChatMessage) {
    channel_support::history::append_sender_turn(&ctx.conversation_histories, sender_key, turn)
}

pub(crate) fn rollback_orphan_user_turn(ctx: &ChannelRuntimeContext, sender_key: &str, expected_content: &str) -> bool {
    channel_support::history::rollback_orphan_user_turn(&ctx.conversation_histories, sender_key, expected_content)
}


#[cfg(test)]
#[path = "history_tests.rs"]
mod history_tests;
