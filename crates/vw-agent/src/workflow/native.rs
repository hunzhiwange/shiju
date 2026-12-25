use crate::session::processor::{Request, StreamEvent};
use crate::session::ui_types::TokenUsage;
use crate::tools::ToolRuntimeContext;
use std::sync::Arc;
use workflow_engine::{
    WorkflowRuntime,
    native_command::{BoundCommandRequest, CommandEvent, NativeCommandHost},
};

#[path = "native_agent.rs"]
mod agent;

struct NativeCommandAdapter<'a> {
    request: &'a Request,
    context: &'a ToolRuntimeContext,
}

impl NativeCommandHost for NativeCommandAdapter<'_> {
    type Event = StreamEvent;
    fn now_ms() -> u64 {
        crate::session::session::now_ms()
    }
    fn event(event: CommandEvent) -> StreamEvent {
        match event {
            CommandEvent::Tool(event) => StreamEvent::Tool(event),
            CommandEvent::StepStart(created_ms) => {
                StreamEvent::StepStart { step_index: 0, created_ms, model: None }
            }
            CommandEvent::StepFinish(finished_ms) => StreamEvent::StepFinish {
                step_index: 0,
                finished_ms,
                usage: TokenUsage::default(),
                finish_reason: Some("workflow".into()),
                model: None,
            },
            CommandEvent::Delta(text) => StreamEvent::Delta(text),
            CommandEvent::Done => StreamEvent::Done(TokenUsage::default()),
            CommandEvent::Error(error) => StreamEvent::Error(error),
        }
    }
    fn default_runtime(
        &self,
        tx: tokio::sync::mpsc::UnboundedSender<StreamEvent>,
        cancellation: tokio_util::sync::CancellationToken,
    ) -> WorkflowRuntime {
        let request = self.request;
        let context = self.context;
        let tools = Arc::new(agent::NativeTools {
            context: context.clone().with_session_tools(request.session_tools.clone()),
            allowed_tools: request.options.get("allowed_tools").cloned(),
        });
        WorkflowRuntime {
            run_budget: workflow_engine::WorkflowRunBudget::default()
                .with_cancellation(cancellation.clone()),
            provider: Arc::new(crate::providers::session_llm::SessionLlmProvider::new()),
            model: request.model.clone().unwrap_or_default(),
            temperature: 0.2,
            tool_provider: Some(tools),
            agent_provider: Some(Arc::new(agent::NativeAgent {
                parent: request.clone(),
                events: tx.clone(),
                cancellation: cancellation.clone(),
            })),
            knowledge_provider: None,
            document_extractor: None,
            pause_store: None,
        }
    }
}

pub(crate) fn run_bound_command(
    request: &Request,
    context: &ToolRuntimeContext,
    emit: &mut (impl FnMut(StreamEvent) -> bool + Send),
) -> bool {
    let host = NativeCommandAdapter { request, context };
    let binding = BoundCommandRequest {
        query: &request.query,
        root: request.root.as_deref(),
        acp_test: request.options.get("acp_test").and_then(serde_json::Value::as_bool)
            == Some(true),
        current_tenant: crate::session::ui_store::current_tenant_scope,
    };
    crate::session::prompt::block_on(workflow_engine::native_command::run_command(
        &host,
        binding,
        request.abort_token.clone().unwrap_or_default(),
        emit,
    ))
}

#[cfg(test)]
#[path = "native_tests.rs"]
mod tests;
