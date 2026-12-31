use crate::session::llm;
#[cfg(any(test, target_arch = "wasm32"))]
use crate::session::message::AssistantError;
use crate::tools::ToolSpec;
use serde_json::Value;
#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use session_engine::llm_runner::LlmStep;
#[cfg(test)]
use session_engine::llm_runner::collect_llm_step_from_stream;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use session_engine::llm_runner::{
    LlmStep, input_length_range_max, is_prompt_too_long_error, is_request_too_long_error,
};
use session_engine::processor_events::StreamEvent;
pub(crate) struct AgentLlmStreamHost;
impl session_engine::llm_runner::LlmStreamHost for AgentLlmStreamHost {
    fn spawn(
        session_id: String,
        messages: Vec<Value>,
        system: Vec<String>,
        model: Option<String>,
        options: Value,
        tools: std::collections::HashMap<String, ToolSpec>,
        abort_rx: tokio::sync::watch::Receiver<bool>,
        tx: std::sync::mpsc::Sender<llm::StreamEvent>,
    ) -> std::thread::JoinHandle<()> {
        spawn_llm_stream_thread(session_id, messages, system, model, options, tools, abort_rx, tx)
    }

    fn spawn_stream(
        session_id: String,
        messages: Vec<Value>,
        system: Vec<String>,
        model: Option<String>,
        options: Value,
        tools: std::collections::HashMap<String, ToolSpec>,
        abort_rx: tokio::sync::watch::Receiver<bool>,
    ) -> session_engine::llm_runner::SpawnedStream {
        spawn_llm_stream_task(session_id, messages, system, model, options, tools, abort_rx)
    }
}
#[cfg(test)]
fn spawn_llm_stream_task(
    session_id: String,
    messages: Vec<serde_json::Value>,
    system: Vec<String>,
    model: Option<String>,
    options: serde_json::Value,
    tools: std::collections::HashMap<String, ToolSpec>,
    abort_rx: tokio::sync::watch::Receiver<bool>,
) -> session_engine::llm_runner::SpawnedStream {
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var_os("VW_RECOVERY_WINDOW_HTTP").is_some() {
        return spawn_real_llm_stream_task(
            session_id, messages, system, model, options, tools, abort_rx,
        );
    }
    let (tx, rx) = std::sync::mpsc::channel::<llm::StreamEvent>();
    let handle =
        spawn_llm_stream_thread(session_id, messages, system, model, options, tools, abort_rx, tx);
    session_engine::llm_runner::SpawnedStream::Mpsc {
        rx,
        handle: session_engine::llm_runner::StreamTaskHandle::Thread(handle),
    }
}

#[cfg(all(not(test), not(target_arch = "wasm32")))]
use spawn_real_llm_stream_task as spawn_llm_stream_task;

#[cfg(all(not(test), target_arch = "wasm32"))]
fn spawn_llm_stream_task(
    session_id: String,
    messages: Vec<serde_json::Value>,
    system: Vec<String>,
    model: Option<String>,
    options: serde_json::Value,
    tools: std::collections::HashMap<String, ToolSpec>,
    abort_rx: tokio::sync::watch::Receiver<bool>,
) -> session_engine::llm_runner::SpawnedStream {
    let (tx, rx) = std::sync::mpsc::channel::<llm::StreamEvent>();
    let handle =
        spawn_llm_stream_thread(session_id, messages, system, model, options, tools, abort_rx, tx);
    session_engine::llm_runner::SpawnedStream::Mpsc {
        rx,
        handle: session_engine::llm_runner::StreamTaskHandle::Thread(handle),
    }
}
#[cfg(test)]
fn spawn_llm_stream_thread(
    session_id: String,
    messages: Vec<serde_json::Value>,
    system: Vec<String>,
    model: Option<String>,
    options: serde_json::Value,
    tools: std::collections::HashMap<String, ToolSpec>,
    abort_rx: tokio::sync::watch::Receiver<bool>,
    tx: std::sync::mpsc::Sender<llm::StreamEvent>,
) -> std::thread::JoinHandle<()> {
    if std::env::var_os("VW_RECOVERY_WINDOW_HTTP").is_some() {
        return spawn_real_llm_stream_thread(
            session_id, messages, system, model, options, tools, abort_rx, tx,
        );
    }
    llm_runner_tests::record_test_llm_messages(
        session_id.clone(),
        messages,
        options,
        system,
        model,
        tools.values().cloned().collect(),
    );
    llm_runner_tests::spawn_test_llm_stream_thread(&session_id, tools, abort_rx, tx)
}

#[cfg(not(test))]
use spawn_real_llm_stream_thread as spawn_llm_stream_thread;

#[cfg(not(target_arch = "wasm32"))]
fn llm_stream_runtime() -> &'static tokio::runtime::Runtime {
    llm_runtime::prompt::shared_runtime()
}

#[cfg(not(target_arch = "wasm32"))]
fn llm_stream_handle() -> tokio::runtime::Handle {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) if handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => {
            handle
        }
        _ => llm_stream_runtime().handle().clone(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_real_llm_stream_task(
    session_id: String,
    messages: Vec<serde_json::Value>,
    system: Vec<String>,
    model: Option<String>,
    options: serde_json::Value,
    tools: std::collections::HashMap<String, ToolSpec>,
    abort_rx: tokio::sync::watch::Receiver<bool>,
) -> session_engine::llm_runner::SpawnedStream {
    let (sender_guard, queue) = session_engine::llm_runner::new_queued_stream_channel();
    let (done_tx, done_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let chatgpt_local = crate::provider::connections::chatgpt::local();
    let turn_models = llm_runtime::prompt::TURN_CONNECTION_MODELS.try_with(Clone::clone).ok();
    let turn_stream_ctx = llm_runtime::prompt::TURN_STREAM_CONTEXT.try_with(Clone::clone).ok();
    let tool_context = crate::tools::current_tool_use_context();
    let tenant = crate::session::ui_store::current_tenant_scope();
    let employee = llm::employee_context::processor_launch(&tenant, &session_id);
    let project =
        crate::project::instance::project().map(|project| crate::project::instance::Context {
            directory: crate::project::instance::directory(),
            worktree: crate::project::instance::worktree(),
            project,
        });
    let handle = llm_stream_handle();
    handle.spawn(async move {
        let sender = sender_guard.sender();
        let request = crate::session::ui_store::with_tenant_scope(tenant, async move {
            let usage_session = session_id.clone();
            let request = async move {
                llm::stream_chat_with_tools_for_session_with_abort_async(
                    session_id,
                    messages,
                    system,
                    model,
                    options,
                    tools,
                    Some(abort_rx),
                    true,
                    move |event| {
                        sender.send(event);
                    },
                )
                .await;
            };
            let request = crate::usage_bridge::native::with_session(usage_session, request);
            let request = async move {
                match tool_context {
                    Some(context) => crate::tools::scope_tool_use_context(context, request).await,
                    None => request.await,
                }
            };
            match project {
                Some(context) => crate::project::instance::provide_context(context, request).await,
                None => request.await,
            }
        });
        let request = llm::employee_context::with_worker_launch(employee, request);
        let request = crate::provider::connections::chatgpt::with_local(chatgpt_local, request);
        let request = async move {
            if let Some(cache) = turn_stream_ctx {
                llm_runtime::prompt::TURN_STREAM_CONTEXT.scope(cache, request).await;
            } else {
                request.await;
            }
        };
        if let Some(models) = turn_models {
            llm_runtime::prompt::TURN_CONNECTION_MODELS.scope(models, request).await;
        } else {
            request.await;
        }
        drop(sender_guard);
        let _ = done_tx.send(Ok(()));
    });
    session_engine::llm_runner::SpawnedStream::Queued {
        queue,
        handle: session_engine::llm_runner::StreamTaskHandle::Tokio { done_rx },
    }
}

fn spawn_real_llm_stream_thread(
    session_id: String,
    messages: Vec<serde_json::Value>,
    system: Vec<String>,
    model: Option<String>,
    options: serde_json::Value,
    tools: std::collections::HashMap<String, ToolSpec>,
    abort_rx: tokio::sync::watch::Receiver<bool>,
    tx: std::sync::mpsc::Sender<llm::StreamEvent>,
) -> std::thread::JoinHandle<()> {
    #[cfg(not(target_arch = "wasm32"))]
    let chatgpt_local = crate::provider::connections::chatgpt::local();
    let turn_models = llm_runtime::prompt::TURN_CONNECTION_MODELS.try_with(Clone::clone).ok();
    let turn_stream_ctx = llm_runtime::prompt::TURN_STREAM_CONTEXT.try_with(Clone::clone).ok();
    let tool_context = crate::tools::current_tool_use_context();
    let tenant = crate::session::ui_store::current_tenant_scope();
    #[cfg(not(target_arch = "wasm32"))]
    let employee = llm::employee_context::processor_launch(&tenant, &session_id);
    let project =
        crate::project::instance::project().map(|project| crate::project::instance::Context {
            directory: crate::project::instance::directory(),
            worktree: crate::project::instance::worktree(),
            project,
        });
    std::thread::spawn(move || {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (
                session_id,
                messages,
                system,
                model,
                options,
                tools,
                abort_rx,
                turn_models,
                turn_stream_ctx,
                tool_context,
                tenant,
                project,
            );
            let _ = tx.send(llm::StreamEvent::Error(AssistantError::Unknown {
                message: "Not supported on Web".to_string(),
            }));
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let runtime = llm_stream_runtime();
            let request = crate::session::ui_store::with_tenant_scope(tenant, async move {
                let usage_session = session_id.clone();
                let request = async move {
                    llm::stream_chat_with_tools_for_session_with_abort_async(
                        session_id,
                        messages,
                        system,
                        model,
                        options,
                        tools,
                        Some(abort_rx),
                        true,
                        move |event| {
                            let _ = tx.send(event);
                        },
                    )
                    .await;
                };
                let request = crate::usage_bridge::native::with_session(usage_session, request);
                let request = async move {
                    match tool_context {
                        Some(context) => {
                            crate::tools::scope_tool_use_context(context, request).await
                        }
                        None => request.await,
                    }
                };
                match project {
                    Some(context) => {
                        crate::project::instance::provide_context(context, request).await
                    }
                    None => request.await,
                }
            });
            let request = llm::employee_context::with_worker_launch(employee, request);
            let request = crate::provider::connections::chatgpt::with_local(chatgpt_local, request);
            let request = async move {
                if let Some(cache) = turn_stream_ctx {
                    llm_runtime::prompt::TURN_STREAM_CONTEXT.scope(cache, request).await;
                } else {
                    request.await;
                }
            };
            if let Some(models) = turn_models {
                runtime
                    .block_on(llm_runtime::prompt::TURN_CONNECTION_MODELS.scope(models, request));
            } else {
                runtime.block_on(request);
            }
        }
    })
}

pub(crate) fn run_llm_step(
    session_id: &str,
    messages: &[serde_json::Value],
    system: &[String],
    model: Option<String>,
    options: &serde_json::Value,
    available_tools: &[ToolSpec],
    allowed_tools: &std::collections::HashSet<String>,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
) -> Result<LlmStep, String> {
    session_engine::llm_runner::run_llm_step::<AgentLlmStreamHost>(
        session_id,
        messages,
        system,
        model,
        options,
        available_tools,
        allowed_tools,
        on_event,
        cancellation,
    )
}
pub(crate) fn run_llm_step_with_budget(
    session_id: &str,
    messages: &[Value],
    system: &[String],
    model: Option<String>,
    options: &Value,
    available_tools: &[ToolSpec],
    allowed_tools: &std::collections::HashSet<String>,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    budget: &mut super::recovery::RetryBudget,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
) -> Result<LlmStep, String> {
    session_engine::llm_runner::run_llm_step_with_budget::<AgentLlmStreamHost>(
        session_id,
        messages,
        system,
        model,
        options,
        available_tools,
        allowed_tools,
        on_event,
        budget,
        cancellation,
    )
}
#[cfg(test)]
#[path = "../../../../libs/session-engine/tests/host_suites/llm_runner_tests.rs"]
mod llm_runner_tests;
#[cfg(test)]
pub(crate) use llm_runner_tests::{
    ChannelCancelStream, enqueue_test_llm_stream, register_channel_cancel_stream,
    take_test_llm_messages, take_test_llm_stream_tool_ids, test_llm_stream_guard,
    test_llm_stream_guard_async,
};
