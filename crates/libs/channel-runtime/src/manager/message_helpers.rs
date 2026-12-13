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

pub fn load_prior_turns(
    ctx: &ChannelRuntimeContext,
    history_key: &str,
) -> Vec<ChatMessage> {
    ctx
        .conversation_histories
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(history_key)
        .cloned()
        .unwrap_or_default()
}
