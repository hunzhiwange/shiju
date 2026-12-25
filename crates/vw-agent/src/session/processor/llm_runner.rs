use crate::session::llm;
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

fn llm_stream_runtime() -> std::io::Result<&'static tokio::runtime::Runtime> {
    static RUNTIME: once_cell::sync::OnceCell<tokio::runtime::Runtime> =
        once_cell::sync::OnceCell::new();
    RUNTIME.get_or_try_init(|| {
        tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build()
    })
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
        let runtime = match llm_stream_runtime() {
            Ok(runtime) => runtime,
            Err(error) => {
                let _ = tx.send(llm::StreamEvent::Error(AssistantError::Unknown {
                    message: error.to_string(),
                }));
                return;
            }
        };
        let request = crate::session::ui_store::with_tenant_scope(tenant, async move {
            let usage_session = session_id.clone();
            let request = async move {
                llm::stream_chat_with_tools_for_session_with_abort(
                    &session_id,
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
                );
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
        #[cfg(not(target_arch = "wasm32"))]
        let request = llm::employee_context::with_worker_launch(employee, request);
        #[cfg(not(target_arch = "wasm32"))]
        let request = crate::provider::connections::chatgpt::with_local(chatgpt_local, request);
        if let Some(models) = turn_models {
            runtime.block_on(llm_runtime::prompt::TURN_CONNECTION_MODELS.scope(models, request));
        } else {
            runtime.block_on(request);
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
