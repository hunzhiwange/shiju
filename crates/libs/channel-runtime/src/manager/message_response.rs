use super::*;
use channel_support::outbound_delivery::{ChannelDeliveryError, DeliveryFailureKind};

#[expect(clippy::too_many_arguments, reason = "Keep the existing response adapter interface")]
pub async fn handle_llm_result(
    host: &'static dyn crate::host::ChannelHost,
    ctx: &ChannelRuntimeContext,
    msg: traits::ChannelMessage,
    target_channel: Option<&Arc<dyn Channel>>,
    route: &ChannelRouteSelection,
    llm_result: LlmExecutionResult,
    history_key: &str,
    history: &[ChatMessage],
    history_len_before_tools: usize,
    started_at: Instant,
    draft_message_id: Option<&str>,
    user_turn_content: &str,
    reaction_done_emoji: &str,
) {
    match llm_result {
        LlmExecutionResult::Cancelled => {
            tracing::info!(
                channel = %msg.channel,
                sender = %msg.sender,
                "Cancelled in-flight channel request due to newer message"
            );
            runtime_trace::record_event(
                "channel_message_cancelled",
                Some(msg.channel.as_str()),
                Some(route.provider.as_str()),
                Some(route.model.as_str()),
                None,
                Some(false),
                Some("cancelled due to newer inbound message"),
                serde_json::json!({
                    "sender": msg.sender,
                    "elapsed_ms": started_at.elapsed().as_millis(),
                }),
            );
            if let (Some(channel), Some(draft_id)) = (target_channel, draft_message_id)
                && let Err(err) = channel.cancel_draft(&msg.reply_target, draft_id).await {
                    tracing::debug!("Failed to cancel draft on {}: {err}", channel.name());
                }
        }
        LlmExecutionResult::Completed(Ok(Ok(response))) => {
            let mut outbound_response = response.text.clone();

            if let Some(hooks) = &ctx.hooks {
                match hooks
                    .run_on_message_sending(
                        msg.channel.clone(),
                        msg.reply_target.clone(),
                        outbound_response.clone(),
                    )
                    .await
                {
                    agent_hooks::HookResult::Cancel(reason) => {
                        tracing::info!(%reason, "outgoing message suppressed by hook");
                        return;
                    }
                    agent_hooks::HookResult::Continue((
                        hook_channel,
                        hook_recipient,
                        mut modified_content,
                    )) => {
                        if hook_channel != msg.channel || hook_recipient != msg.reply_target {
                            tracing::warn!(
                                from_channel = %msg.channel,
                                from_recipient = %msg.reply_target,
                                to_channel = %hook_channel,
                                to_recipient = %hook_recipient,
                                "on_message_sending attempted to rewrite channel routing; only content mutation is applied"
                            );
                        }

                        let modified_len = modified_content.chars().count();
                        if modified_len > CHANNEL_HOOK_MAX_OUTBOUND_CHARS {
                            tracing::warn!(
                                limit = CHANNEL_HOOK_MAX_OUTBOUND_CHARS,
                                attempted = modified_len,
                                "hook-modified outbound content exceeded limit; truncating"
                            );
                            modified_content = truncate_with_ellipsis(
                                &modified_content,
                                CHANNEL_HOOK_MAX_OUTBOUND_CHARS.saturating_sub(3),
                            );
                        }

                        if modified_content != outbound_response {
                            tracing::info!(
                                channel = %msg.channel,
                                sender = %msg.sender,
                                before_len = outbound_response.chars().count(),
                                after_len = modified_content.chars().count(),
                                "outgoing message content modified by hook"
                            );
                        }

                        outbound_response = modified_content;
                    }
                }
            }

            let sanitized_response =
                sanitize_channel_response(&outbound_response, ctx.tools_registry.as_ref());

            let has_reply = !sanitized_response.trim().is_empty();
            let delivered_response = if !has_reply {
                "I encountered malformed tool-call output and could not produce a safe reply. Please try again."
                    .to_string()
            } else {
                sanitized_response
            };

            runtime_trace::record_event(
                "channel_message_response_prepared",
                Some(msg.channel.as_str()),
                Some(route.provider.as_str()),
                Some(route.model.as_str()),
                None,
                Some(true),
                None,
                serde_json::json!({
                    "sender": msg.sender,
                    "elapsed_ms": started_at.elapsed().as_millis(),
                    "response": host.scrub_credentials(&delivered_response),
                }),
            );

            let tool_summary = extract_tool_context_summary(history, history_len_before_tools);

            let history_response = if tool_summary.is_empty() {
                delivered_response.clone()
            } else {
                format!("{tool_summary}\n{delivered_response}")
            };

            let committed_id = if ctx.message_snapshot.is_none() || (response.completed && has_reply) {
                match host.persist_turn(
                    ctx,
                    &msg,
                    route,
                    &history_response,
                    response,
                )
                .await
                {
                    Ok(id) => {
                        append_sender_turn(
                            ctx,
                            history_key,
                            ChatMessage::assistant(&history_response),
                        );
                        id
                    }
                    Err(err) => {
                        rollback_orphan_user_turn(ctx, history_key, user_turn_content);
                        tracing::warn!(channel = %msg.channel, "Could not commit channel reply");
                        let error = agent_providers::sanitize_api_error(&err.to_string());
                        if let Some(channel) = target_channel {
                            deliver_channel_reply(
                                channel,
                                &msg,
                                draft_message_id,
                                &format!("会话持久化失败：{error}。请重试。"),
                            )
                            .await;
                        }
                        return;
                    }
                }
            } else {
                rollback_orphan_user_turn(ctx, history_key, user_turn_content);
                None
            };

            println!(
                "  🤖 Generated reply ({}ms): {}",
                started_at.elapsed().as_millis(),
                truncate_with_ellipsis(&delivered_response, 80)
            );

            if let Some(channel) = target_channel
                && deliver_channel_reply(channel, &msg, draft_message_id, &delivered_response).await
                    && let (Some(id), Some(snapshot)) = (committed_id, &ctx.message_snapshot)
                {
                    mark_retryable_reply(host, snapshot, &id, &msg, delivered_response).await;
                }
        }
        LlmExecutionResult::Completed(Ok(Err(e))) => {
            if agent_loop::core::errors::is_tool_loop_cancelled(&e) {
                tracing::info!(
                    channel = %msg.channel,
                    sender = %msg.sender,
                    "Cancelled in-flight channel request due to newer message"
                );
                runtime_trace::record_event(
                    "channel_message_cancelled",
                    Some(msg.channel.as_str()),
                    Some(route.provider.as_str()),
                    Some(route.model.as_str()),
                    None,
                    Some(false),
                    Some("cancelled during tool-call loop"),
                    serde_json::json!({
                        "sender": msg.sender,
                        "elapsed_ms": started_at.elapsed().as_millis(),
                    }),
                );
                if let (Some(channel), Some(draft_id)) = (target_channel, draft_message_id)
                    && let Err(err) = channel.cancel_draft(&msg.reply_target, draft_id).await {
                        tracing::debug!("Failed to cancel draft on {}: {err}", channel.name());
                    }
            }
            else if is_context_window_overflow_error(&e) {
                let error_text = "⚠️ Context window exceeded and context compaction could not recover the request. Your history is unchanged. Please retry or start a new session.";
                eprintln!(
                    "  ⚠️ Context window exceeded after {}ms",
                    started_at.elapsed().as_millis()
                );

                runtime_trace::record_event(
                    "channel_message_error",
                    Some(msg.channel.as_str()),
                    Some(route.provider.as_str()),
                    Some(route.model.as_str()),
                    None,
                    Some(false),
                    Some("context window exceeded"),
                    serde_json::json!({
                        "sender": msg.sender,
                        "elapsed_ms": started_at.elapsed().as_millis(),
                        "history_compacted": false,
                    }),
                );

                if let Some(channel) = target_channel {
                    if let Some(draft_id) = draft_message_id {
                        let _ =
                            channel.finalize_draft(&msg.reply_target, draft_id, error_text).await;
                    } else {
                        let _ = channel
                            .send(
                                &SendMessage::new(error_text, &msg.reply_target)
                                    .in_thread(msg.thread_ts.clone()),
                            )
                            .await;
                    }
                }
            }
            else if is_tool_iteration_limit_error(&e) {
                let limit = ctx.max_iterations.max(1);
                let pause_text = format!(
                    "⚠️ Reached tool-iteration limit ({limit}) for this turn. Context and progress were preserved. Reply \"continue\" to resume, or increase `agents.main.max_iterations`."
                );

                runtime_trace::record_event(
                    "channel_message_error",
                    Some(msg.channel.as_str()),
                    Some(route.provider.as_str()),
                    Some(route.model.as_str()),
                    None,
                    Some(false),
                    Some("tool iteration limit reached"),
                    serde_json::json!({
                        "sender": msg.sender,
                        "elapsed_ms": started_at.elapsed().as_millis(),
                        "max_iterations": limit,
                    }),
                );

                append_sender_turn(
                    ctx,
                    history_key,
                    ChatMessage::assistant(
                        "[Task paused at tool-iteration limit — context preserved. Ask to continue.]",
                    ),
                );

                if let Some(channel) = target_channel {
                    if let Some(draft_id) = draft_message_id {
                        let _ =
                            channel.finalize_draft(&msg.reply_target, draft_id, &pause_text).await;
                    } else {
                        let _ = channel
                            .send(
                                &SendMessage::new(pause_text, &msg.reply_target)
                                    .in_thread(msg.thread_ts.clone()),
                            )
                            .await;
                    }
                }
            }
            else {
                eprintln!("  ❌ LLM error after {}ms: {e}", started_at.elapsed().as_millis());

                let safe_error = agent_providers::sanitize_api_error(&e.to_string());

                runtime_trace::record_event(
                    "channel_message_error",
                    Some(msg.channel.as_str()),
                    Some(route.provider.as_str()),
                    Some(route.model.as_str()),
                    None,
                    Some(false),
                    Some(&safe_error),
                    serde_json::json!({
                        "sender": msg.sender,
                        "elapsed_ms": started_at.elapsed().as_millis(),
                    }),
                );

                let should_rollback_user_turn = e
                    .downcast_ref::<model_types::ProviderCapabilityError>()
                    .is_some_and(|capability| capability.capability.eq_ignore_ascii_case("vision"));

                let rolled_back = should_rollback_user_turn
                    && rollback_orphan_user_turn(ctx, history_key, user_turn_content);

                if !rolled_back {
                    append_sender_turn(
                        ctx,
                        history_key,
                        ChatMessage::assistant("[Task failed — not continuing this request]"),
                    );
                }

                if let Some(channel) = target_channel {
                    if let Some(draft_id) = draft_message_id {
                        let _ = channel
                            .finalize_draft(&msg.reply_target, draft_id, &format!("⚠️ Error: {e}"))
                            .await;
                    } else {
                        let _ = channel
                            .send(
                                &SendMessage::new(format!("⚠️ Error: {e}"), &msg.reply_target)
                                    .in_thread(msg.thread_ts.clone()),
                            )
                            .await;
                    }
                }
            }
        }
        LlmExecutionResult::Completed(Err(_)) => {
            let timeout_msg = format!(
                "LLM response timed out after {}s (base={}s, max_iterations={})",
                channel_message_timeout_budget_secs(ctx.message_timeout_secs, ctx.max_iterations),
                ctx.message_timeout_secs,
                ctx.max_iterations
            );

            runtime_trace::record_event(
                "channel_message_timeout",
                Some(msg.channel.as_str()),
                Some(route.provider.as_str()),
                Some(route.model.as_str()),
                None,
                Some(false),
                Some(&timeout_msg),
                serde_json::json!({
                    "sender": msg.sender,
                    "elapsed_ms": started_at.elapsed().as_millis(),
                }),
            );

            eprintln!("  ❌ {} (elapsed: {}ms)", timeout_msg, started_at.elapsed().as_millis());

            append_sender_turn(
                ctx,
                history_key,
                ChatMessage::assistant("[Task timed out — not continuing this request]"),
            );

            if let Some(channel) = target_channel {
                let error_text =
                    "⚠️ Request timed out while waiting for the model. Please try again.";
                if let Some(draft_id) = draft_message_id {
                    let _ = channel.finalize_draft(&msg.reply_target, draft_id, error_text).await;
                } else {
                    let _ = channel
                        .send(
                            &SendMessage::new(error_text, &msg.reply_target)
                                .in_thread(msg.thread_ts.clone()),
                        )
                        .await;
                }
            }
        }
    }

    if let Some(channel) = target_channel {
        let _ = channel.remove_reaction(&msg.reply_target, &msg.id, "\u{1F440}").await;
        let _ = channel.add_reaction(&msg.reply_target, &msg.id, reaction_done_emoji).await;
    }
}

async fn deliver_channel_reply(
    channel: &Arc<dyn Channel>,
    msg: &traits::ChannelMessage,
    draft_message_id: Option<&str>,
    reply: &str,
) -> bool {
    if let Some(draft_id) = draft_message_id {
        match channel.finalize_draft(&msg.reply_target, draft_id, reply).await {
            Ok(()) => return false,
            Err(error) => {
                if error.downcast_ref::<ChannelDeliveryError>().is_some_and(|delivery| {
                    delivery.confirmed_parts > 0 || delivery.kind == DeliveryFailureKind::Unknown
                }) {
                    log_delivery_failure(channel.name(), &error);
                    return false;
                }
                tracing::warn!(
                    channel = channel.name(),
                    "Draft finalization failed; using new-message fallback"
                );
            }
        }
    }
    if let Err(error) = channel
        .send(&SendMessage::new(reply, &msg.reply_target).in_thread(msg.thread_ts.clone()))
        .await
    {
        log_delivery_failure(channel.name(), &error);
        return error.downcast_ref::<ChannelDeliveryError>().is_some_and(|delivery| {
            delivery.confirmed_parts == 0 && delivery.kind != DeliveryFailureKind::Unknown
        });
    }
    false
}

#[doc(hidden)]
pub async fn mark_retryable_reply(
    host: &'static dyn crate::host::ChannelHost,
    snapshot: &ChannelMessageSnapshot,
    id: &str,
    msg: &traits::ChannelMessage,
    reply: String,
) {
    if host.retry_reply(snapshot, id, msg, reply)
        .await
        .is_err()
    {
        tracing::warn!(channel = %msg.channel, "Could not record retryable channel delivery");
    }
}

pub async fn reconcile_channel_reply(
    host: &'static dyn crate::host::ChannelHost,
    snapshot: &ChannelMessageSnapshot,
    msg: &traits::ChannelMessage,
    channel: Option<&Arc<dyn Channel>>,
) -> bool {
    match host.take_reply(snapshot, msg).await {
        Ok(None) => false,
        Ok(Some((id, reply))) => {
            if let (Some(channel), Some(reply)) = (channel, reply)
                && deliver_channel_reply(channel, msg, None, &reply).await
            {
                mark_retryable_reply(host, snapshot, &id, msg, reply).await;
            }
            true
        }
        Err(_) => {
            tracing::warn!(channel = %msg.channel, "Could not check for a committed channel reply");
            if let Some(channel) = channel {
                deliver_channel_reply(channel, msg, None, "会话记录暂不可用，请重试。").await;
            }
            true
        }
    }
}

fn log_delivery_failure(channel: &str, error: &anyhow::Error) {
    if let Some(delivery) = error.downcast_ref::<ChannelDeliveryError>() {
        tracing::warn!(
            channel,
            confirmed_parts = delivery.confirmed_parts,
            total_parts = delivery.total_parts,
            failed_part_index = delivery.failed_part_index,
            kind = ?delivery.kind,
            "Channel reply delivery stopped"
        );
    } else {
        tracing::warn!(channel, "Channel reply delivery failed");
    }
}
