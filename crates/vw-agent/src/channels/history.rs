//! 通道历史操作的宿主适配；消息、会话和线程按完整聊天身份隔离。

use super::*;

/// 消息级记忆键包含完整聊天身份和平台消息 ID。
pub(crate) fn conversation_memory_key(msg: &traits::ChannelMessage) -> String {
    channel_support::history::conversation_memory_key(msg, crate::session::ui_store::current_tenant_scope())
}

/// 聊天身份包含租户、实例、房间、主题和发送者，结构化编码保留字段边界。
/// 执行路径使用 `scoped_history_key` 再加入已解析的项目 ID。
pub(crate) fn conversation_history_key(msg: &traits::ChannelMessage) -> String {
    channel_support::history::conversation_history_key(msg, crate::session::ui_store::current_tenant_scope())
}

/// 中断与历史使用完整聊天身份，包含租户、实例、房间、主题和发送者。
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
