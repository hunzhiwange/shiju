use super::*;

pub fn log_inbound_message(msg: &traits::ChannelMessage) {
    println!(
        "  💬 [{}] from {}: {}",
        msg.channel,
        msg.sender,
        truncate_with_ellipsis(&msg.content, 80)
    );
    runtime_trace::record_event(
        "channel_message_inbound",
        Some(msg.channel.as_str()),
        None,
        None,
        None,
        None,
        None,
        serde_json::json!({
            "sender": msg.sender,
            "message_id": msg.id,
            "reply_target": msg.reply_target,
            "content_preview": truncate_with_ellipsis(&msg.content, 160),
        }),
    );
}

pub async fn apply_inbound_hooks(
    ctx: &ChannelRuntimeContext,
    msg: traits::ChannelMessage,
) -> Option<traits::ChannelMessage> {
    if let Some(hooks) = &ctx.hooks {
        match hooks.run_on_message_received(msg).await {
            agent_hooks::HookResult::Cancel(reason) => {
                tracing::info!(%reason, "incoming message dropped by hook");
                None
            }
            agent_hooks::HookResult::Continue(modified) => Some(modified),
        }
    } else {
        Some(msg)
    }
}

pub async fn notify_provider_init_failure(
    msg: &traits::ChannelMessage,
    target_channel: Option<&Arc<dyn Channel>>,
    provider_name: &str,
    err: anyhow::Error,
) {
    let safe_err = agent_providers::sanitize_api_error(&err.to_string());
    let message = format!(
        "⚠️ Failed to initialize provider `{}`. Please run `/models` to choose another provider.\nDetails: {safe_err}",
        provider_name
    );
    if let Some(channel) = target_channel {
        let _ = channel
            .send(&SendMessage::new(message, &msg.reply_target).in_thread(msg.thread_ts.clone()))
            .await;
    }
}

pub async fn maybe_auto_save_message(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
) {
    if ctx.auto_save_memory && msg.content.chars().count() >= AUTOSAVE_MIN_MESSAGE_CHARS {
        let scope_key = ctx.message_snapshot.as_ref().map(|snapshot| snapshot.scope.key());
        let autosave_key = match scope_key.as_deref() {
            Some(scope) => {
                serde_json::to_string(&(scope, &msg.id)).expect("serializable memory identity")
            }
            None => channel_support::history::conversation_memory_key(msg, channel_chat_scope(ctx, msg).tenant),
        };
        let _ = ctx
            .memory
            .store(&autosave_key, &msg.content, MemoryCategory::Conversation, scope_key.as_deref())
            .await;
    }
}

pub fn has_prior_history(ctx: &ChannelRuntimeContext, history_key: &str) -> bool {
    ctx.conversation_histories
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(history_key)
        .is_some_and(|turns| !turns.is_empty())
}

pub async fn load_prior_turns(
    ctx: &ChannelRuntimeContext,
    history_key: &str,
    user_turn_content: &str,
    had_prior_history: bool,
) -> Vec<ChatMessage> {
    let prior_turns_raw = ctx
        .conversation_histories
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(history_key)
        .cloned()
        .unwrap_or_default();

    let mut prior_turns = prior_turns_raw;

    if !had_prior_history {
        let memory_context = build_memory_context(
            ctx.memory.as_ref(),
            user_turn_content,
            ctx.min_relevance_score,
            ctx.message_snapshot.as_ref().map(|_| history_key),
        )
        .await;
        if let Some(last_turn) = prior_turns.last_mut()
            && last_turn.role == "user" && !memory_context.is_empty() {
                last_turn.content = format!("{memory_context}{user_turn_content}");
            }
    }

    prior_turns
}
