use agent_multimodal as multimodal;
use agent_multimodal::ocr::ImageTextExtractor;
use model_types::{ChatMessage, ProviderCapabilityError, ToolCall, ToolCallKind};
use tool_types::Tool;
use agent_util::truncate_with_ellipsis;
use agent_project::{self as project, instance};
use std::sync::Arc;
use super::chat_host::{GatewayChatHost, AppState, SharedQueryEngine};

pub async fn session_query_engine<H: GatewayChatHost>(
    state: &AppState<H>,
    session_id: &str,
) -> anyhow::Result<SharedQueryEngine<H>> {
    let fork = H::forked_session(session_id).await?;
    let cache_key = session_query_engine_key::<H>(session_id);
    {
        let engines = state.session_query_engines.lock().await;
        if let Some(engine) = engines.get(&cache_key) {
            return Ok(Arc::clone(engine));
        }
    }

    let mut config = state.config.lock().clone();
    if let Some(info) = &fork {
        config.workspace_dir = info.directory.clone().into();
    }
    let mut engine =
        H::new_engine(
            config,
            session_id,
            Some(Arc::clone(&state.provider)),
            state.hook_runtime.clone(),
        )
        .await?;
    if let Some(info) = fork {
        let context = fork_context::<H>(&info).await?;
        let history = instance::provide_context(context, async {
            let (_, protocol) = H::load_fork_history(&info).await?;
            session_engine::compaction_checkpoint::restore(&session_engine::compaction_checkpoint::scope_for_directory(&H::tenant(), &instance::directory()), &info.id, &protocol).await.map_err(anyhow::Error::msg)
        })
        .await?;
        H::replace_history(&mut engine,
            history
                .into_iter()
                .map(|item| {
                    if let Some(calls) = item["tool_calls"].as_array() {
                        let calls = calls
                            .iter()
                            .filter_map(|call| {
                                Some(ToolCall {
                                    kind: ToolCallKind::Function,
                                    namespace: call["namespace"].as_str().map(ToOwned::to_owned),
                                    id: call["id"].as_str()?.to_owned(),
                                    name: call["function"]["name"].as_str()?.to_owned(),
                                    arguments: call["function"]["arguments"].as_str()?.to_owned(),
                                })
                            })
                            .collect::<Vec<_>>();
                        ChatMessage::assistant(
                            agent_loop::core::history::build_native_assistant_history(
                                item["content"].as_str().unwrap_or_default(),
                                &calls,
                                item["reasoning_content"].as_str(),
                            ),
                        )
                    } else if item["role"] == "tool" {
                        ChatMessage::tool(item.to_string())
                    } else {
                        ChatMessage {
                            role: item["role"].as_str().unwrap_or_default().to_owned(),
                            content: item["content"].as_str().unwrap_or_default().to_owned(),
                        }
                    }
                })
                .collect(),
        );
    }
    let created = Arc::new(tokio::sync::Mutex::new(engine));

    let mut engines = state.session_query_engines.lock().await;
    Ok(Arc::clone(engines.entry(cache_key).or_insert_with(|| Arc::clone(&created))))
}

pub fn session_query_engine_key<H: GatewayChatHost>(
    session_id: &str,
) -> (vw_api_transport::TenantScope, String) {
    (H::tenant(), session_id.to_owned())
}

async fn fork_context<H: GatewayChatHost>(info: &session_info::Info) -> anyhow::Result<instance::Context> {
    let tenant = H::tenant();
    let (project, worktree) = project::from_directory(&tenant, &info.directory).await?;
    anyhow::ensure!(project.id == info.project_id, "fork belongs to another project");
    Ok(instance::Context { directory: info.directory.clone(), worktree, project })
}

pub async fn invalidate_session_query_engine<H: GatewayChatHost>(state: &AppState<H>, session_id: &str) {
    let mut engines = state.session_query_engines.lock().await;
    engines.remove(&session_query_engine_key::<H>(session_id));
}

pub async fn invalidate_all_session_query_engines<H: GatewayChatHost>(state: &AppState<H>) {
    state.session_query_engines.lock().await.clear();
}

pub async fn fork_session_query_engine<H: GatewayChatHost>(
    state: &AppState<H>,
    source_session_id: &str,
    target_session_id: &str,
) -> anyhow::Result<()> {
    let source_engine = {
        let engines = state.session_query_engines.lock().await;
        engines.get(&session_query_engine_key::<H>(source_session_id)).cloned()
    };

    let Some(source_engine) = source_engine else {
        return Ok(());
    };

    let snapshot = H::snapshot(&*source_engine.lock().await);
    let config = state.config.lock().clone();
    let mut forked_engine =
        H::new_engine(
            config,
            target_session_id,
            Some(Arc::clone(&state.provider)),
            state.hook_runtime.clone(),
        )
        .await?;
    H::restore_snapshot(&mut forked_engine, snapshot);

    let mut engines = state.session_query_engines.lock().await;
    engines.insert(
        session_query_engine_key::<H>(target_session_id),
        Arc::new(tokio::sync::Mutex::new(forked_engine)),
    );
    Ok(())
}

pub async fn run_gateway_chat_simple<H: GatewayChatHost>(state: &AppState<H>, message: &str) -> anyhow::Result<String> {
    let extractor = H::extractor();
    run_gateway_chat_simple_with_extractor::<H>(state, message, &extractor).await
}

pub async fn run_gateway_chat_simple_with_extractor<H: GatewayChatHost>(
    state: &AppState<H>,
    message: &str,
    extractor: &dyn ImageTextExtractor,
) -> anyhow::Result<String> {
    let user_messages = vec![ChatMessage::user(message)];

    let (system_prompt, protocol_messages) = {
        let config_guard = state.config.lock();
        H::simple_prompt(&config_guard, &state.model)?
    };

    let mut messages = Vec::with_capacity(protocol_messages.len() + 1 + user_messages.len());
    messages.extend(protocol_messages);
    messages.push(ChatMessage::system(system_prompt));
    messages.extend(user_messages);

    let multimodal_config = state.config.lock().multimodal.clone();
    let image_marker_count = multimodal::count_image_markers(&messages);
    let prepared = if image_marker_count == 0 {
        multimodal::prepare_messages_for_provider(&messages, &multimodal_config).await?
    } else if multimodal_config.ocr.enabled && !multimodal_config.ocr.model_supports_images {
        multimodal::ocr::prepare_messages_with_ocr(&messages, &multimodal_config, extractor).await?
    } else if state.provider.supports_vision() {
        multimodal::prepare_messages_for_provider(&messages, &multimodal_config).await?
    } else {
        return Err(ProviderCapabilityError {
            provider: "gateway".to_string(),
            capability: "vision".to_string(),
            message: format!(
                "received {image_marker_count} image marker(s), but this provider does not support vision input"
            ),
        }
        .into());
    };

    state.provider.chat_with_history(&prepared.messages, &state.model, state.temperature).await
}

pub async fn run_gateway_chat_with_tools<H: GatewayChatHost>(
    state: &AppState<H>,
    message: &str,
    session_id: &str,
) -> anyhow::Result<String> {
    let engine = session_query_engine::<H>(state, session_id).await?;
    let mut engine = engine.lock_owned().await;
    let response = match H::forked_session(session_id).await? {
        Some(info) => {
            instance::provide_context(fork_context::<H>(&info).await?, H::submit_message(&mut engine, message))
                .await
        }
        None => H::submit_message(&mut engine, message).await,
    };

    if response.is_ok() {
        let session_state = H::stats(&engine);
        tracing::debug!(
            session_id,
            turn_count = session_state.turn_count,
            llm_calls = session_state.llm_calls,
            total_tokens = session_state.total_tokens,
            input_tokens = session_state.input_tokens,
            output_tokens = session_state.output_tokens,
            cached_tokens = session_state.cached_tokens,
            reasoning_tokens = session_state.reasoning_tokens,
            non_system_messages = session_state.non_system_messages,
            remaining_history_messages = session_state.remaining_history_messages,
            max_history_messages = session_state.max_history_messages,
            "gateway chat query engine session state"
        );
    }

    response
}

pub fn sanitize_gateway_response(response: &str, tools: &[Box<dyn Tool>]) -> String {
    let sanitized = channel_support::format::sanitize_visible_channel_response(&session_engine::child_agent::run::visible_answer_from_execution_output(response), tools);
    let sanitized = truncate_with_ellipsis(&sanitized, 16_000);
    let sanitized =
        sanitized.strip_suffix("...").map_or(sanitized.clone(), |prefix| format!("{prefix}…"));
    if sanitized.is_empty() && !response.trim().is_empty() {
        "I encountered malformed tool-call output and could not produce a safe reply. Please try again."
            .to_string()
    } else {
        sanitized
    }
}

pub fn log_channel_message(channel: &str, sender: &str, content: &str) {
    tracing::info!("{} message from {}: {}", channel, sender, truncate_with_ellipsis(content, 50));
}

#[cfg(test)]
#[path = "sanitize_tests.rs"]
mod sanitize_tests;
