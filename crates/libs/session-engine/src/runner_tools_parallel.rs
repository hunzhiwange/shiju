use super::*;
use crate::tool_file_links::maybe_inject_file_link;
use crate::tool_output::{
    compact_tool_output, compact_tool_output_for_ui, sanitize_tool_input,
    sanitize_tool_input_for_ui,
};
use crate::tools_exec::{
    BatchComputed, ToolExecutionHost, completed_session_payload, completed_tool_payload_for_ui,
    denied_tool_payload, denied_tool_payload_with_input, error_tool_payload,
    error_tool_payload_with_input, is_agent_tool, is_non_todo_tool,
    preserve_full_output_in_session, record_computed_tool, running_tool_payload,
    should_emit_running_tool, stable_tool_call_id, tool_stream_event,
};
use std::ops::Range;
use std::sync::Arc;
use tool_assembly::ToolCallError;
use tool_context::host::ContextHost;
use tool_types::{Tool, ToolExtraMessage, ToolSpec, find_registered_tool};

pub const MAX_PARALLEL_CONCURRENT_TOOLS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolExecutionBatch {
    pub parallel: bool,
    pub range: Range<usize>,
}

pub fn partition_tool_calls<T>(
    calls: &[T],
    mut is_parallel_safe: impl FnMut(&T) -> bool,
) -> Vec<ToolExecutionBatch> {
    let mut batches = Vec::new();
    let mut parallel_start: Option<usize> = None;

    for (index, call) in calls.iter().enumerate() {
        if is_parallel_safe(call) {
            parallel_start.get_or_insert(index);
        } else {
            if let Some(start) = parallel_start.take() {
                batches
                    .push(ToolExecutionBatch { parallel: index - start > 1, range: start..index });
            }
            batches.push(ToolExecutionBatch { parallel: false, range: index..index + 1 });
        }
    }

    if let Some(start) = parallel_start.take() {
        let end = calls.len();
        batches.push(ToolExecutionBatch { parallel: end - start > 1, range: start..end });
    }

    batches
}

fn find_tool_spec_in_slice(tools: &[Arc<dyn Tool>], name: &str) -> Option<ToolSpec> {
    if let Some(tool) = tools.iter().find(|tool| tool.name() == name) {
        return Some(tool.spec());
    }
    find_registered_tool(tools, name).map(|tool| tool.spec())
}

pub fn tool_spec_is_concurrency_safe(spec: &ToolSpec) -> bool {
    spec.concurrency_safe && spec.read_only && !spec.destructive && !spec.requires_user_interaction
}

pub fn can_run_tool_in_parallel<H: RunnerHost>(
    call: &model_types::ToolCall,
    ctx: &ToolRuntimeContext<H::CtxHost>,
    allowed_tools: &HashSet<String>,
    is_last_step: bool,
) -> bool {
    if is_last_step
        || call.kind != model_types::ToolCallKind::Function
        || !allowed_tools.contains(call.name.as_str())
        || is_agent_tool(&call.name)
        || matches!(call.name.as_str(), "batch" | "skill")
        || call.name == config_tools::COMPUTER_CONTROL_TOOL_ID
        || tool_types::todo_ids::is_todo_write_tool_id(&call.name)
    {
        return false;
    }

    let spec = if !ctx.session_tools().is_empty() {
        find_tool_spec_in_slice(ctx.session_tools().tools(), &call.name)
    } else {
        ctx.tool_use_context()
            .tool_catalog()
            .and_then(|snapshot| find_tool_spec_in_slice(snapshot.tools(), &call.name))
    };
    let Some(spec) = spec else {
        return false;
    };
    if !tool_spec_is_concurrency_safe(&spec) {
        return false;
    }

    let context = ctx.tool_use_context();
    if <H::CtxHost as ContextHost>::needs_approval(&context, &spec.id) {
        return false;
    }
    context.native_permission_action(&spec.id, &spec.aliases, "*")
        == permission_runtime::next::Action::Allow
}

pub fn execute_concurrent_batch_with<T, R, F>(
    items: &[T],
    max_parallel: usize,
    execute: F,
) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(usize, &T) -> R + Sync,
{
    if items.is_empty() {
        return Vec::new();
    }
    let worker_count = max_parallel.clamp(1, MAX_PARALLEL_CONCURRENT_TOOLS).min(items.len());
    if worker_count <= 1 || items.len() <= 1 {
        return items.iter().enumerate().map(|(index, item)| execute(index, item)).collect();
    }

    #[cfg(target_arch = "wasm32")]
    {
        items.iter().enumerate().map(|(index, item)| execute(index, item)).collect()
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let next_index = AtomicUsize::new(0);
        let mut results: Vec<Option<R>> = (0..items.len()).map(|_| None).collect();
        let (tx, rx) = std::sync::mpsc::channel::<(usize, R)>();

        std::thread::scope(|scope| {
            for _ in 0..worker_count {
                let tx = tx.clone();
                let next_index = &next_index;
                let execute = &execute;
                scope.spawn(move || {
                    loop {
                        let index = next_index.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(index) else {
                            break;
                        };
                        let value = execute(index, item);
                        let _ = tx.send((index, value));
                    }
                });
            }
            drop(tx);
            for (index, value) in rx {
                results[index] = Some(value);
            }
        });

        results
            .into_iter()
            .map(|item| item.expect("concurrent tool batch worker must produce a result"))
            .collect()
    }
}

struct PlannedConcurrentCall<H: ToolExecutionHost> {
    call_id: String,
    model_call_id: String,
    name: String,
    input: String,
    input_sanitized: String,
    input_ui: String,
    ctx: ToolRuntimeContext<H>,
}

struct ComputedConcurrentCall {
    model_call_id: String,
    computed: BatchComputed,
    content_for_model: String,
    extra_messages: Vec<ToolExtraMessage>,
}

fn execute_single_concurrent_call<H: ToolExecutionHost>(
    planned: PlannedConcurrentCall<H>,
) -> ComputedConcurrentCall {
    let PlannedConcurrentCall {
        call_id,
        model_call_id,
        name,
        input,
        input_sanitized,
        input_ui,
        ctx,
    } = planned;

    let execution = tool_assembly::runtime::execute_tool_call(&name, &input, &ctx);
    let success = execution.as_ref().is_ok_and(|result| result.is_success());
    let (ui_payload, session_message, content_for_model, extra_messages) = match execution {
        Ok(v) if matches!(name.as_str(), "knowledge_search" | "knowledge_read") => {
            let status = if success { "completed" } else { "failed" };
            let summary = serde_json::json!({ "status": status });
            (summary.clone(), format!("tool {name}\n{summary}\n"), v.model_text(), Vec::new())
        }
        Ok(v) => {
            let extra_messages = v.extra_messages.clone();
            let output_full = maybe_inject_file_link(&name, &input, &ctx, &v.model_text());
            let output_ui = compact_tool_output_for_ui(&name, &output_full);
            let output_for_model = compact_tool_output(&name, &output_full);
            let output_session = if preserve_full_output_in_session(&name) {
                output_full
            } else {
                output_for_model.clone()
            };
            (
                completed_tool_payload_for_ui(&name, &input_ui, &v, &output_ui),
                format!(
                    "tool {}\n{}\n",
                    name,
                    completed_session_payload(&input_ui, &output_session)
                ),
                output_for_model,
                extra_messages,
            )
        }
        Err(denied) => match denied {
            ToolCallError::Denied { .. } => {
                let content = denied.message().to_string();
                (
                    denied_tool_payload_with_input(&input_ui, &denied),
                    format!("tool {}\n{}\n", name, denied_tool_payload(&denied)),
                    content,
                    Vec::new(),
                )
            }
            ToolCallError::Failed(content) => (
                error_tool_payload_with_input(&input_sanitized, &content),
                format!("tool {}\n{}\n", name, error_tool_payload(&content)),
                content,
                Vec::new(),
            ),
        },
    };

    let output_for_model = success.then(|| content_for_model.clone());
    let error_for_model = (!success).then(|| content_for_model.clone());
    let computed = BatchComputed {
        call_id,
        tool: name.clone(),
        input_sanitized,
        ui_payload,
        session_message,
        is_non_todo: is_non_todo_tool(&name),
        success,
        output_for_model,
        error_for_model,
    };

    ComputedConcurrentCall { model_call_id, computed, content_for_model, extra_messages }
}

#[cfg(not(target_arch = "wasm32"))]
struct ConcurrentToolWorkerScope<H: ToolExecutionHost> {
    tenant: Option<vw_api_transport::TenantScope>,
    project: Option<agent_project::instance::Context>,
    host: H::AgentToolScope,
}

#[cfg(not(target_arch = "wasm32"))]
impl<H: ToolExecutionHost> ConcurrentToolWorkerScope<H> {
    fn capture() -> Self {
        use agent_project::instance;
        Self {
            tenant: session_store::ui_store::explicit_tenant_scope(),
            host: H::capture_agent_tool_scope(),
            project: instance::project().map(|project| instance::Context {
                directory: instance::directory(),
                worktree: instance::worktree(),
                project,
            }),
        }
    }

    fn run<T>(&self, execute: impl FnOnce() -> T) -> T {
        let execute = || H::with_agent_tool_scope(&self.host, execute);
        let run_in_project = || match &self.project {
            Some(context) => {
                agent_project::instance::provide_context_sync(context.clone(), execute)
            }
            None => execute(),
        };
        match &self.tenant {
            Some(tenant) => {
                session_store::ui_store::with_tenant_scope_sync(tenant.clone(), run_in_project)
            }
            None => run_in_project(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_concurrent_tools_and_record<H: RunnerHost>(
    session: &mut Session,
    ctx: &ToolRuntimeContext<H::CtxHost>,
    grouped_calls: &[model_types::ToolCall],
    build_tool_context: impl Fn(&str) -> ToolRuntimeContext<H::CtxHost>,
    max_parallel: usize,
    emit_ui: bool,
    on_event: &mut impl FnMut(StreamEvent) -> bool,
    tool_state: &mut ToolSessionState,
    session_protocol: &mut DesktopSessionProtocol,
    llm_messages: &mut Vec<Value>,
) {
    let mut planned = Vec::with_capacity(grouped_calls.len());
    for call in grouped_calls {
        let call_ctx = build_tool_context(&call.id);
        let input_sanitized = sanitize_tool_input(&call.name, &call.arguments);
        let input_ui = sanitize_tool_input_for_ui(&call.name, &call.arguments);
        let call_id = stable_tool_call_id(&call_ctx, &call.name, &input_sanitized);
        let tool_input_for_trace =
            if matches!(call.name.as_str(), "knowledge_search" | "knowledge_read") {
                String::new()
            } else {
                crate::tool_output::truncate_string(&input_sanitized, 200)
            };
        tracing::debug!(
            target: "vw_agent",
            session_id = %call_ctx.session,
            tool_name = %call.name,
            tool_input = %tool_input_for_trace,
            "session processor executing concurrency-safe tool in parallel batch"
        );
        if should_emit_running_tool(emit_ui, &call.name) {
            on_event(tool_stream_event(
                call_id.clone(),
                &call.name,
                running_tool_payload(&input_ui, &call.name),
            ));
        }
        planned.push(PlannedConcurrentCall {
            call_id,
            model_call_id: call.id.clone(),
            name: call.name.clone(),
            input: call.arguments.clone(),
            input_sanitized,
            input_ui,
            ctx: call_ctx,
        });
    }

    let limit = max_parallel.clamp(1, MAX_PARALLEL_CONCURRENT_TOOLS).min(planned.len());
    #[cfg(target_arch = "wasm32")]
    let computed_list: Vec<ComputedConcurrentCall> =
        planned.into_iter().map(execute_single_concurrent_call).collect();

    #[cfg(not(target_arch = "wasm32"))]
    let computed_list: Vec<ComputedConcurrentCall> = {
        let worker_scope = Arc::new(ConcurrentToolWorkerScope::<H::CtxHost>::capture());
        let planned_count = planned.len();
        llm_runtime::prompt::block_on(async move {
            let sem = Arc::new(tokio::sync::Semaphore::new(limit));
            let mut out: Vec<Option<ComputedConcurrentCall>> =
                (0..planned_count).map(|_| None).collect();
            let mut set = tokio::task::JoinSet::new();

            for (index, item) in planned.into_iter().enumerate() {
                let sem = Arc::clone(&sem);
                let worker_scope = Arc::clone(&worker_scope);
                let fallback_model_call_id = item.model_call_id.clone();
                let fallback_call_id = item.call_id.clone();
                let fallback_tool = item.name.clone();
                let fallback_input_sanitized = item.input_sanitized.clone();
                set.spawn(async move {
                    let _permit = sem
                        .acquire_owned()
                        .await
                        .expect("concurrent tool semaphore must stay open");
                    let outcome = tokio::task::spawn_blocking(move || {
                        worker_scope.run(|| execute_single_concurrent_call(item))
                    })
                    .await
                    .unwrap_or_else(|join_error| {
                        let error = format!("Concurrent tool worker error: {join_error}");
                        let computed = BatchComputed {
                            call_id: fallback_call_id,
                            tool: fallback_tool.clone(),
                            input_sanitized: fallback_input_sanitized.clone(),
                            ui_payload: error_tool_payload_with_input(
                                &fallback_input_sanitized,
                                &error,
                            ),
                            session_message: format!(
                                "tool {}\n{}\n",
                                fallback_tool,
                                error_tool_payload(&error)
                            ),
                            is_non_todo: is_non_todo_tool(&fallback_tool),
                            success: false,
                            output_for_model: None,
                            error_for_model: Some(error.clone()),
                        };
                        ComputedConcurrentCall {
                            model_call_id: fallback_model_call_id,
                            computed,
                            content_for_model: error,
                            extra_messages: Vec::new(),
                        }
                    });
                    (index, outcome)
                });
            }

            while let Some(res) = set.join_next().await {
                let (index, outcome) = res.expect("concurrent tool join task must not panic");
                out[index] = Some(outcome);
            }

            out.into_iter().flatten().collect()
        })
    };

    for mut item in computed_list {
        let tool_name = item.computed.tool.clone();
        let success = item.computed.success;
        record_computed_tool(session, item.computed, emit_ui, on_event, tool_state);
        if matches!(tool_name.as_str(), "knowledge_search" | "knowledge_read")
            && let Some(ids) = ctx.tool_use_context().knowledge_dataset_ids()
        {
            item.content_for_model =
                tool_state.knowledge.stage(&tool_name, success, &item.content_for_model, ids);
        }
        session_protocol.consume_tool_output(&tool_name, &item.extra_messages, llm_messages);
        llm_messages.push(crate::runner_messages::tool_result_to_message(
            &item.model_call_id,
            &item.content_for_model,
        ));
    }
}
