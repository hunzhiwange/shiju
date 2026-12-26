use axum::{Extension, Router, http::StatusCode};
use gateway_agent_scheduler::{
    MAX_TASK_CREATION_DRAFT_OUTPUT_BYTES, TaskCreationDraftAgent, TaskCreationDraftRuntime,
};
use gateway_session::message_host::MessageHost;
use gateway_types::ApiError;
use std::sync::{Arc, LazyLock};
use task_scheduler_core::domain::AgentSchedulerContext;
use tokio_util::sync::CancellationToken;
use vw_api_acp_model::{
    acp_model_source::{AcpModelSourceUpdate, AcpSessionModelSelection},
    acp_session::AcpSessionOptions,
};
use vw_api_chat::chat::GatewayChatStreamRequest;

use super::session::stream;

use crate::agent_scheduler::runner::gateway_executor::SchedulerGatewayHost;
type StoreBackedAgentSchedulerGateway =
    gateway_agent_scheduler::store_gateway::StoreBackedAgentSchedulerGateway<SchedulerGatewayHost>;
type SharedAgentSchedulerGateway = Arc<dyn gateway_agent_scheduler::AgentSchedulerGateway>;

static SCHEDULER: LazyLock<Arc<StoreBackedAgentSchedulerGateway>> = LazyLock::new(|| {
    Arc::new(
        StoreBackedAgentSchedulerGateway::default()
            .with_background_runtime(tokio::runtime::Handle::current()),
    )
});

pub(crate) fn scheduler() -> &'static dyn gateway_agent_scheduler::AgentSchedulerGateway {
    SCHEDULER.as_ref()
}

pub(crate) fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    router_with_gateway(SCHEDULER.clone())
        .layer(Extension(Arc::new(DraftRuntime) as Arc<dyn TaskCreationDraftRuntime>))
}

pub(crate) async fn run_automatic_dispatch() {
    SCHEDULER.run_automatic_dispatch().await;
}

fn router_with_gateway<S: Clone + Send + Sync + 'static>(
    gateway: SharedAgentSchedulerGateway,
) -> Router<S> {
    let copy = gateway_agent_scheduler::task_copy_router(gateway.clone());
    let router = gateway_agent_scheduler::router_with_gateway(gateway)
        .merge(copy)
        .route_layer(axum::middleware::from_fn(crate::gateway::user_scope::session_user));
    #[cfg(test)]
    let router = router.layer(axum::middleware::from_fn(acceptance::test_default_tenant_scope));
    router
}
struct DraftRuntime;

#[async_trait::async_trait]
impl TaskCreationDraftRuntime for DraftRuntime {
    async fn agent(
        &self,
        context: &AgentSchedulerContext,
        agent_id: &str,
    ) -> Result<TaskCreationDraftAgent, ApiError> {
        let scope = context.scope().project_scope().clone();
        let directory = draft_directory(context)?;
        let agent_id = agent_id.to_owned();
        stream::Host::with_tenant_instance(scope.tenant_scope().clone(), directory, move || {
            Box::pin(async move {
                if crate::project::instance::project().is_none_or(|project| {
                    project.id != scope.project_id().as_ref()
                }) {
                    return Err(ApiError::not_found("project not found"));
                }
                let profile = crate::agent::get(&agent_id)
                    .await
                    .ok_or_else(|| ApiError::bad_request("unknown or disabled task draft agent"))?;
                match profile.runtime {
                    config_agent::AgentRuntime::Native => Ok(TaskCreationDraftAgent::Native),
                    config_agent::AgentRuntime::Acp { backend } => {
                        if backend != "codex" || !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                            return Err(ApiError::bad_request(
                                "this ACP agent cannot guarantee read-only task drafting on this gateway",
                            ));
                        }
                        let mut options = AcpSessionOptions::default();
                        crate::session::llm::annotate_acp_model_source(&mut options, &backend);
                        Ok(TaskCreationDraftAgent::Acp {
                            backend,
                            capabilities: options.model_source_capabilities,
                            force_model_selection: profile.force_model_selection,
                        })
                    }
                }
            })
        }).await
    }

    fn bundled_plan_skill(&self) -> Result<&'static str, ApiError> {
        skill_core::bundled::bundled_skill_dir("create-task-plans")
            .and_then(|dir| dir.get_file("SKILL.md"))
            .and_then(|file| file.contents_utf8())
            .ok_or_else(|| ApiError::internal("bundled create-task-plans skill unavailable"))
    }

    async fn complete(
        &self,
        context: AgentSchedulerContext,
        request: GatewayChatStreamRequest,
        cancellation: CancellationToken,
    ) -> Result<String, ApiError> {
        let scope = context.scope().project_scope().clone();
        let directory = draft_directory(&context)?;
        stream::Host::with_tenant_instance(
            scope.tenant_scope().clone(),
            directory.clone(),
            move || {
                Box::pin(async move {
                    if crate::project::instance::project()
                        .is_none_or(|project| project.id != scope.project_id().as_ref())
                    {
                        return Err(ApiError::not_found("project not found"));
                    }
                    let session =
                        request.session_id.as_ref().map(|id| id.0.as_str()).unwrap_or_default();
                    let agent_id = request.agent.as_deref().unwrap_or_default();
                    let profile = crate::agent::get(agent_id).await.ok_or_else(|| {
                        ApiError::bad_request("unknown or disabled task draft agent")
                    })?;
                    match profile.runtime {
                        config_agent::AgentRuntime::Native if session.is_empty() => {}
                        config_agent::AgentRuntime::Acp { backend }
                            if !session.is_empty() && backend == "codex" =>
                        {
                            if request.acp_native_selection().map_err(ApiError::bad_request)?
                                .flatten().is_some_and(|selection| {
                                    selection.backend != backend || profile.force_model_selection
                                })
                            {
                                return Err(ApiError::bad_request("task draft ACP binding changed"));
                            }
                            crate::session::llm::validate_acp_model_source(
                                session,
                                &AcpModelSourceUpdate {
                                    agent: backend,
                                    selection: AcpSessionModelSelection {
                                        source: request.acp_model_source,
                                        model: request.model.clone(),
                                        provider_id: None,
                                    },
                                },
                            )
                            .await
                            .map_err(ApiError::bad_request)?;
                        }
                        _ => {
                            return Err(ApiError::bad_request(
                                "task draft agent changed; retry generation",
                            ));
                        }
                    }
                    if session.is_empty() {
                        collect_task_draft(
                            scope.tenant_scope().clone(),
                            directory,
                            request,
                            cancellation,
                        )
                        .await
                    } else {
                        let tools = Arc::new(
                            crate::tools::ToolUseContext::new(
                                session.to_owned(),
                                Some(directory.clone()),
                            )
                            .with_channel("desktop")
                            .with_full_access_enabled(false),
                        );
                        crate::tools::scope_tool_use_context(
                            tools,
                            collect_task_draft(
                                scope.tenant_scope().clone(),
                                directory,
                                request,
                                cancellation,
                            ),
                        )
                        .await
                    }
                })
            },
        )
        .await
    }
}

fn draft_directory(context: &AgentSchedulerContext) -> Result<String, ApiError> {
    context
        .project_path()
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| ApiError::bad_request("invalid task draft project directory"))
}

async fn collect_task_draft(
    tenant: vw_api_transport::TenantScope,
    directory: String,
    request: GatewayChatStreamRequest,
    cancellation: CancellationToken,
) -> Result<String, ApiError> {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    let mut received_bytes = 0usize;
    const OUTPUT_LIMIT_ERROR: &str = "task draft exceeded the output size limit; retry generation";
    let start = gateway_session::stream::start_gateway_chat_producer::<stream::Host>(
        tenant,
        directory,
        request,
        Some(false),
        Some(cancellation.clone()),
        None,
        move |event, _| {
            if event["type"] == "chat.delta"
                && let Some(delta) = event.get("delta").and_then(serde_json::Value::as_str)
            {
                received_bytes = received_bytes.saturating_add(delta.len());
                if received_bytes > MAX_TASK_CREATION_DRAFT_OUTPUT_BYTES {
                    let _ = sender.send(serde_json::json!({
                        "type": "chat.error", "error": OUTPUT_LIMIT_ERROR,
                    }));
                    cancellation.cancel();
                    return false;
                }
            }
            sender.send(event).is_ok()
        },
    )
    .await;
    start.map_err(|_| draft_model_error())?;

    let mut bad_finish = false;
    let response = gateway_session::stream::collect_scheduler_gateway_chat_stream_payloads(
        receiver,
        |event| {
            if event["type"] == "chat.step_finish" {
                bad_finish |= !crate::session::runtime::is_successful_finish_reason(
                    event.get("finish_reason").and_then(serde_json::Value::as_str),
                );
            }
        },
    )
    .await
    .map_err(|error| {
        if error.message == OUTPUT_LIMIT_ERROR {
            ApiError { status: StatusCode::BAD_GATEWAY, message: error.message }
        } else {
            draft_model_error()
        }
    })?;
    if bad_finish {
        return Err(ApiError {
            status: StatusCode::BAD_GATEWAY,
            message: "model returned an incomplete task draft; retry generation".into(),
        });
    }
    Ok(session_engine::child_agent::history::visible_answer_from_execution_output(&response.output))
}

fn draft_model_error() -> ApiError {
    ApiError {
        status: StatusCode::BAD_GATEWAY,
        message: "task draft model failed; check the selected agent and model, then retry".into(),
    }
}

#[cfg(test)]
#[path = "agent_scheduler_acceptance.rs"]
mod acceptance;
