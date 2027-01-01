use super::collaboration::executor::{self, Observer};
use serde_json::Value;
use std::{future::Future, path::Path};
use vw_api_transport::TenantScope;

use gateway_session::stream_host::{EmployeeAuthorization, PromptInput, StreamHost};
pub(crate) struct Host;
#[cfg(not(target_arch = "wasm32"))]
use crate::provider::connections::chatgpt;
#[cfg(not(target_arch = "wasm32"))]
type ChatGptLocal = chatgpt::Local;
#[cfg(target_arch = "wasm32")]
type ChatGptLocal = ();

impl gateway_session::message_host::MessageHost for Host {
    fn current_tenant_scope() -> TenantScope {
        crate::session::ui_store::current_tenant_scope()
    }
    fn resolve_directory(
        query: &gateway_instance::host::InstanceQuery,
        headers: &axum::http::HeaderMap,
    ) -> String {
        crate::gateway::instance::resolve_directory(
            &crate::gateway::instance::InstanceQuery { directory: query.directory.clone() },
            headers,
        )
    }
    fn with_tenant_instance<T: Send + 'static>(
        tenant: TenantScope,
        directory: String,
        action: impl FnOnce() -> gateway_instance::host::HostFuture<Result<T, gateway_types::ApiError>>
        + Send
        + 'static,
    ) -> gateway_instance::host::HostFuture<Result<T, gateway_types::ApiError>> {
        Box::pin(super::shared::with_tenant_instance(tenant, directory, action))
    }
}
impl StreamHost for Host {
    type ToolContext =
        (Option<std::sync::Arc<crate::tools::ToolUseContext>>, (ChatGptLocal, Option<Observer>));
    type Approval = std::sync::Arc<crate::approval::ApprovalManager>;
    fn tool_context() -> Self::ToolContext {
        (
            crate::tools::current_tool_use_context(),
            (
                #[cfg(not(target_arch = "wasm32"))]
                chatgpt::local(),
                #[cfg(target_arch = "wasm32")]
                (),
                executor::observer(),
            ),
        )
    }
    fn with_chat_knowledge_scope(
        (context, execution): Self::ToolContext,
        tenant: &TenantScope,
        session: &str,
        ids: Vec<String>,
    ) -> Self::ToolContext {
        let context = context.unwrap_or_else(|| {
            std::sync::Arc::new(crate::tools::ToolUseContext::new(session, None))
        });
        if context.session() != session
            || context.tenant_scope() != *tenant
            || context.is_delegated()
            || context.is_task_reply()
        {
            return (Some(context), execution);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if context.run_worktree_owner().is_some() {
            return (Some(context), execution);
        }
        let context = (*context).clone().with_chat_knowledge_scope(ids);
        (Some(std::sync::Arc::new(context)), execution)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn scheduler_owns_session(session: &str) -> bool {
        crate::tools::current_tool_use_context().is_some_and(|context| {
            context.session() == session
                && context.tenant_scope() == crate::session::ui_store::current_tenant_scope()
                && (context.run_worktree_owner().is_some() || context.is_task_reply())
        })
    }
    fn resolve_acp_source(
        backend: &str,
        source: Option<vw_api_acp_model::acp_model_source::AcpModelSource>,
    ) -> Result<vw_api_acp_model::acp_model_source::AcpModelSource, &'static str> {
        use vw_api_acp_model::acp_model_source::{
            AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
        };
        let mut options = vw_api_acp_model::acp_session::AcpSessionOptions::default();
        crate::session::llm::annotate_acp_model_source(&mut options, backend);
        let source = source.unwrap_or(AcpModelSource::SessionModel);
        for capability in options.model_source_capabilities {
            match capability {
                AcpModelSourceCapability::Supported { source: supported }
                    if source == supported =>
                {
                    return Ok(source);
                }
                AcpModelSourceCapability::Unsupported { source: unsupported, reason }
                    if source == unsupported =>
                {
                    return Err(reason.message());
                }
                _ => {}
            }
        }
        Err(AcpModelSourceRejectionReason::UnsupportedCli.message())
    }
    async fn authenticated_tool_context(
        tenant: &TenantScope,
        session: Option<&str>,
        headers: &axum::http::HeaderMap,
        local_media_principal: Option<[u8; 32]>,
    ) -> (Self::ToolContext, Option<[u8; 32]>) {
        let (inherited, execution) = Self::tool_context();
        let inherited = inherited.map(|context| {
            if context.media_authority().is_some() {
                std::sync::Arc::new((*context).clone().with_media_authority(None))
            } else {
                context
            }
        });
        let Some(session) = session else {
            return ((inherited, execution), None);
        };
        let Ok(identity) = super::super::media::authenticate_request(
            tenant.clone(),
            headers,
            local_media_principal,
        )
        .await
        else {
            return ((inherited, execution), None);
        };
        let principal = identity.principal();
        let context = inherited
            .filter(|context| context.session() == session && context.tenant_scope() == *tenant)
            .map_or_else(|| crate::tools::ToolUseContext::new(session, None), |ctx| (*ctx).clone())
            .with_media_authority(Some((principal, tokio::runtime::Handle::current())));
        ((Some(std::sync::Arc::new(context)), execution), Some(principal))
    }
    async fn approval_manager() -> Self::Approval {
        crate::gateway::approval_state::approval_manager_for_current_instance().await
    }
    async fn with_tenant_scope<T: Send>(
        tenant: TenantScope,
        future: impl Future<Output = T> + Send,
    ) -> T {
        crate::session::ui_store::with_tenant_scope(tenant, future).await
    }
    fn now_ms() -> u64 {
        crate::session::session::now_ms()
    }
    fn is_successful_finish_reason(reason: Option<&str>) -> bool {
        crate::session::runtime::is_successful_finish_reason(reason)
    }
    async fn agent(name: &str) -> Option<config_agent::AgentDefinitionConfig> {
        crate::agent::get(name).await
    }
    async fn config() -> anyhow::Result<config_aggregate::Config> {
        Ok(crate::config::get_current().await?)
    }
    #[cfg(not(target_arch = "wasm32"))]
    async fn repair_native_media_model(
        locked: Option<&str>,
        requested: Option<&str>,
        has_image: bool,
    ) -> Option<gateway_session::stream_host::NativeMediaRouting> {
        super::super::media::image_turn::repair_native_media_model(locked, requested, has_image)
            .await
    }
    async fn native_agent_defaults(
        config: &config_aggregate::Config,
        name: &str,
        model: Option<&str>,
        path: &Path,
    ) -> anyhow::Result<Option<session_engine::capability_policy::NativeAgentDefaults>> {
        crate::session::capability_policy::native_agent_defaults(config, name, model, path).await
    }
    async fn load_binding(
        session: &str,
    ) -> anyhow::Result<Option<session_engine::agent_binding::AgentBinding>> {
        crate::session::agent_binding::load(session).await
    }
    async fn authorize_employee(
        tenant: &TenantScope,
        headers: &axum::http::HeaderMap,
    ) -> Result<EmployeeAuthorization, gateway_types::ApiError> {
        super::employee_account::authorize(tenant, headers).await
    }
    async fn prepare_binding(
        session: &str,
        agent: Option<&str>,
        model: Option<&str>,
        path: &Path,
        employee: session_engine::admission::EmployeeAdmission<'_>,
    ) -> anyhow::Result<(session_engine::agent_binding::AgentBinding, config_aggregate::Config)>
    {
        session_engine::admission::prepare_with_employee::<
            crate::session::agent_binding::AdmissionHost,
        >(session, agent, None, model, path, employee)
        .await
    }
    async fn resolve_full_access(
        session: &str,
        explicit: Option<bool>,
        initial: bool,
    ) -> anyhow::Result<bool> {
        crate::session::agent_binding::resolve_full_access(session, explicit, initial).await
    }
    async fn fork_execution(
        project: &str,
        session: &str,
    ) -> anyhow::Result<Option<session_engine::fork_execution::ForkExecution>> {
        crate::session::fork_execution::load_scoped(project, session).await
    }
    async fn start_fork_execution(project: &str, session: &str) -> anyhow::Result<()> {
        crate::session::fork_execution::start(project, session).await
    }
    fn locked_acp_model(
        session: &str,
        directory: &str,
    ) -> Result<Option<vw_api_acp_model::acp_model_source::AcpSessionModelSelection>, String> {
        crate::session::llm::locked_acp_model(session, directory)
    }
    async fn forked_session(session: &str) -> anyhow::Result<Option<session_info::Info>> {
        Ok(crate::session::session::forked_session(session).await?)
    }
    async fn load_fork_history(
        info: &session_info::Info,
    ) -> anyhow::Result<(Vec<session_ui_types::ChatMessage>, Vec<Value>)> {
        Ok(crate::session::session::load_fork_history(info).await?)
    }
    async fn project_from_directory(
        tenant: &TenantScope,
        directory: &str,
    ) -> anyhow::Result<(agent_project::Info, String)> {
        Ok(crate::project::from_directory(tenant, directory).await?)
    }
    async fn refresh_stream_diff_summary(
        session: &str,
    ) -> anyhow::Result<Option<session_info::Summary>> {
        Ok(crate::session::summary::refresh_stream_diff_summary(session).await?)
    }
    fn spawn_first_response_title(
        runtime: &tokio::runtime::Handle,
        request_context: &Self::ToolContext,
        tenant: TenantScope,
        context: agent_project::instance::Context,
        session: String,
        preview: String,
        model: Option<String>,
    ) {
        crate::session::title::spawn_first_response_title(
            runtime,
            (request_context.1).0.clone(),
            tenant,
            context,
            session,
            preview,
            model,
        )
    }
    fn start_prompt(
        tenant: TenantScope,
        context: &Self::ToolContext,
        approval: Self::Approval,
        mut input: PromptInput,
        mut before_emit: impl FnMut(&session_port::PromptEvent) + Send + 'static,
    ) -> session_port::PromptTurn {
        use super::super::cli_workbench;
        let (context, (_execution, observer)) = context.clone();
        let authorized = observer.as_ref().is_none_or(|o| {
            o.begin(&input.session, input.assistant_message_id.clone()) && o.bind(&mut input.options)
        });
        let workbench_turn = input
            .options
            .as_object_mut()
            .and_then(|options| options.remove(cli_workbench::TURN_OPTION));
        if let Some(turn_id) = workbench_turn.as_ref().and_then(Value::as_str)
            && let Some(assistant_id) = input.assistant_message_id.as_deref()
        {
            cli_workbench::bind_assistant_message(&tenant, &input.session, turn_id, assistant_id);
        }
        let employee = input.employee.take().map(|(target, authorization)| {
            crate::session::llm::employee_context::Launch::new(
                tenant.clone(),
                input.session.clone(),
                target,
                authorization.account_scope,
                authorization.credential,
                authorization.stop,
            )
        });
        crate::session::ui_store::with_tenant_scope_sync(tenant, || {
            let start = || {
                let (mut request, persisted_history, prompt_rx) =
                    gateway_session::prompt_adapter::prepare_request(approval, input);
                if let (Some(observer), Some(prompt)) =
                    (&observer, request.non_cli_approval_context.as_mut())
                {
                    prompt.prompt_tx = observer.prompts.clone();
                }
                crate::session::runtime::start_prompt_with_runner(
                    request,
                    move |request, mut emit| {
                        if !authorized {
                            emit(session_engine::processor_events::StreamEvent::Error(
                                "Child session binding changed".into(),
                            ));
                            return;
                        }
                        let _approval_prompt_rx = prompt_rx;
                        #[cfg(not(target_arch = "wasm32"))]
                        use super::super::media::image_turn;
                        #[cfg(not(target_arch = "wasm32"))]
                        let (mut request, mut persisted_history) = (request, persisted_history);
                        #[cfg(not(target_arch = "wasm32"))]
                        if employee.is_none() {
                            let context = match image_turn::chat_workflow(&mut request) {
                                Ok(None) => {
                                    if let Some(selection) =
                                        image_turn::selection(&request.options, &request.query)
                                    {
                                        image_turn::run(selection, &request, emit);
                                        return;
                                    }
                                    super::super::media::image_followup::context(&request)
                                }
                                Ok(Some(context)) => Ok(Some(context)),
                                Err(code) => Err(code.message()),
                            };
                            match context {
                                Ok(Some(content)) => {
                                    if let Some(history) = persisted_history.as_mut() {
                                        history.push(
                                            serde_json::json!({"role": "user", "content": content}),
                                        );
                                    }
                                    request.history.push(session_ui_types::ChatMessage {
                                        role: session_ui_types::ChatRole::User,
                                        content,
                                        model: None,
                                        think_timing: Vec::new(),
                                        processing_timing: None,
                                    });
                                }
                                Ok(None) => {}
                                Err(error) => {
                                    emit(session_engine::processor_events::StreamEvent::Error(
                                        error.into(),
                                    ));
                                    return;
                                }
                            }
                        }
                        let run = || {
                            crate::session::llm::employee_context::with_processor_launch(
                                employee,
                                || {
                                    crate::session::processor::run_gateway_turn(
                                        request,
                                        persisted_history,
                                        move |event| {
                                            if let Some(observer) = &observer
                                                && !observer.observe(&event)
                                            {
                                                emit(session_engine::processor_events::StreamEvent::Error(
                                                    "Controlled child step rejected".into(),
                                                ));
                                                return false;
                                            }
                                            gateway_session::prompt_adapter::observe_event(
                                                &event,
                                                &mut before_emit,
                                            );
                                            emit(event)
                                        },
                                    )
                                },
                            )
                        };
                        #[cfg(not(target_arch = "wasm32"))]
                        chatgpt::with_local_sync(_execution, run);
                        #[cfg(target_arch = "wasm32")]
                        run();
                    },
                )
            };
            match context {
                Some(context) => crate::tools::scope_tool_use_context_sync(context, start),
                None => start(),
            }
        })
    }
}

use gateway_session::stream as domain;

#[cfg(test)]
use super::shared::with_tenant_instance;
use crate::gateway::instance::InstanceQuery;
#[cfg(test)]
use crate::{project::instance, session as agent_session};
use axum::response::IntoResponse;
use axum::{Extension, Json, extract::Query, http::HeaderMap};
#[cfg(test)]
use gateway_session::stream::*;
#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use gateway_session::stream::{GatewayChatStreamCollected, StreamTurnMessageIds};
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use gateway_session::stream::{
    GatewayChatStreamCollected, StreamTurnMessageIds, split_stream_model_ref,
};
use gateway_types::ApiError;
use session_engine::message;
use session_ui_types as ui_models;
#[cfg(test)]
use tokio::sync::mpsc;
use vw_api_chat::chat::GatewayChatStreamRequest;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn collect_gateway_chat_stream(
    dir: String,
    body: GatewayChatStreamRequest,
) -> Result<GatewayChatStreamCollected, ApiError> {
    domain::collect_gateway_chat_stream::<Host>(dir, body).await
}

pub(crate) async fn collect_controlled_child_chat_stream(
    dir: String,
    body: GatewayChatStreamRequest,
    cancellation: tokio_util::sync::CancellationToken,
) -> Result<GatewayChatStreamCollected, ApiError> {
    use gateway_session::message_host::MessageHost;

    let tenant = Host::current_tenant_scope();
    let cancellation = cancellation.child_token();
    let _cancel_on_drop = cancellation.clone().drop_guard();
    let receiver = Host::with_tenant_instance(tenant.clone(), dir.clone(), move || {
        Box::pin(async move {
            domain::start_subagent_chat_stream::<Host>(tenant, dir, body, cancellation).await
        })
    })
    .await?;
    domain::collect_scheduler_gateway_chat_stream_payloads(receiver, |_| {}).await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn collect_gateway_chat_stream_with_observer(
    dir: String,
    body: GatewayChatStreamRequest,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    domain::collect_gateway_chat_stream_with_observer::<Host>(dir, body, observe_payload).await
}

#[cfg(test)]
pub(crate) async fn collect_background_gateway_chat_stream(
    dir: String,
    body: GatewayChatStreamRequest,
    acp_full_access: bool,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    domain::collect_background_gateway_chat_stream::<Host>(
        dir,
        body,
        acp_full_access,
        observe_payload,
    )
    .await
}

pub(crate) async fn collect_cron_gateway_chat_stream(
    dir: String,
    body: GatewayChatStreamRequest,
    acp_full_access: bool,
) -> Result<GatewayChatStreamCollected, ApiError> {
    domain::collect_cron_gateway_chat_stream::<Host>(dir, body, acp_full_access).await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn collect_scheduler_gateway_chat_stream(
    dir: String,
    body: GatewayChatStreamRequest,
    cancellation: tokio_util::sync::CancellationToken,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    domain::collect_scheduler_gateway_chat_stream::<Host>(dir, body, cancellation, observe_payload)
        .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn persist_stream_chat_turn(
    session_id: &str,
    query: &str,
    assistant_text: &str,
    model: Option<&str>,
    usage: &ui_models::TokenUsage,
    finish_reason: Option<&str>,
    preallocated_ids: Option<&StreamTurnMessageIds>,
    extra_assistant_parts: &[message::Part],
) -> Result<(String, String), ApiError> {
    domain::persist_stream_chat_turn::<Host>(
        session_id,
        query,
        assistant_text,
        model,
        usage,
        finish_reason,
        preallocated_ids,
        extra_assistant_parts,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn persist_child_agent_turn(
    session_id: &str,
    query: &str,
    assistant_text: &str,
    agent_key: &str,
    error: Option<&str>,
) -> Result<(String, String), ApiError> {
    domain::persist_child_agent_turn::<Host>(session_id, query, assistant_text, agent_key, error)
        .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn commit_collected_child_agent_turn(
    session_id: &str,
    prompt: &str,
    terminal_state: session_port::child_agent::ChildAgentTerminalState,
    response: &str,
    (assistant_id, user_id): (String, String),
) -> anyhow::Result<()> {
    domain::commit_collected_child_agent_turn::<Host>(
        session_id,
        prompt,
        terminal_state,
        response,
        (assistant_id, user_id),
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn reserve_stream_agent_session(
    tenant: &TenantScope,
    project_id: &str,
    session_id: &str,
    directory: &str,
    created_ms: u64,
) -> anyhow::Result<()> {
    domain::reserve_stream_agent_session(tenant, project_id, session_id, directory, created_ms)
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn chat_stream(
    Query(query): Query<InstanceQuery>,
    local: Option<Extension<super::employee_account::LocalEmployeeGateway>>,
    peer: Option<Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>,
    media_access: Option<Extension<super::super::media::LocalMediaAccess>>,
    uri: axum::http::Uri,
    headers: HeaderMap,
    Json(body): Json<GatewayChatStreamRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let local = super::employee_account::allowed(local, peer, &headers);
    let tenant = crate::session::ui_store::current_tenant_scope();
    let local_media = super::super::media::local_principal(
        &tenant,
        media_access.as_deref(),
        peer,
        &uri,
        &headers,
    );
    domain::chat_stream_with_employee::<Host>(
        Query(gateway_instance::host::InstanceQuery { directory: query.directory }),
        headers,
        Json(body),
        local,
        local_media,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn chat_stream_stop(
    Extension(tenant): Extension<TenantScope>,
    axum::extract::Path(request_id): axum::extract::Path<String>,
) -> Json<Value> {
    domain::chat_stream_stop(axum::Extension(tenant), axum::extract::Path(request_id)).await
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod stream_tests;

use super::collaboration::{self, CatalogQuery, DirectResult, DirectTurn, Registered, fail};
use gateway_resumable_stream::ResumableProducer;
use gateway_session::collaboration::stream as collaboration_io;
use serde_json::json;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use vw_api_session::{CollaborationError as RunError, CollaborationIntent};
use vw_api_transport::ProjectScope;

pub(super) async fn collaboration_stream(
    Extension(tenant): Extension<TenantScope>,
    Extension(registered): Extension<Registered>,
    Query(query): Query<InstanceQuery>,
    peer: Option<Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>,
    media_access: Option<Extension<super::super::media::LocalMediaAccess>>,
    uri: axum::http::Uri,
    headers: HeaderMap,
    Json(mut body): Json<GatewayChatStreamRequest>,
) -> Result<axum::response::Response, ApiError> {
    let intent = collaboration_io::intent(&body)?;
    registered.require(intent.mode).map_err(fail)?;
    if tenant != crate::session::ui_store::current_tenant_scope()
        || crate::tools::current_tool_use_context().is_some()
        || executor::observer().is_some()
    {
        return Err(fail(RunError::Denied));
    }
    let bound = if let Some(id) = body.session_id.as_ref() {
        let info =
            crate::session::session::get_any(&id.0).await.map_err(|_| fail(RunError::Denied))?;
        if !info.is_user_navigable()
            || info.is_visible_task()
            || info.time.archived.is_some()
            || Host::scheduler_owns_session(&info.id)
        {
            return Err(fail(RunError::Denied));
        }
        Some(info)
    } else {
        None
    };
    let catalog = CatalogQuery {
        directory: query.directory,
        session_id: body.session_id.as_ref().map(|s| s.0.clone()),
        agent: body.agent.clone(),
        model: body.model.clone(),
        allowed_tools: body.allowed_tools.clone(),
        disable_tools: false,
    };
    let dir =
        collaboration::directory(&catalog, &headers, bound.as_ref().map(|s| s.directory.as_str()))?;
    let project = crate::project::accessible_projects(&tenant)
        .await
        .map_err(|_| fail(RunError::Denied))?
        .into_iter()
        .find(|p| {
            bound.as_ref().is_none_or(|info| info.project_id == p.id)
                && (p.worktree == dir || p.sandboxes.contains(&dir))
        })
        .ok_or_else(|| fail(RunError::Denied))?;
    let scope = ProjectScope::new(tenant.clone(), project.id.clone().into())
        .map_err(|_| fail(RunError::Denied))?;
    collaboration::resolve(tenant.clone(), &headers, catalog, None).await?;
    let local = super::super::media::local_principal(
        &tenant,
        media_access.as_deref(),
        peer,
        &uri,
        &headers,
    );
    let principal = super::super::media::authenticate_request(tenant.clone(), &headers, local)
        .await
        .ok()
        .map(|id| id.principal());
    let opened = collaboration_io::open(scope, &dir, &headers, &body, principal).await?;
    if let Some(producer) = opened.producer {
        let session = opened.session;
        body.session_id = Some(session.clone().into());
        let cancel = CancellationToken::new();
        let stop = cancel.clone();
        producer.install_cancellation(move || stop.cancel());
        let ((authenticated, (provider, _)), verified) = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                producer.publish(
                    json!({"type":"chat.error","session_id":session,"error":RunError::Cancelled})
                        .to_string(),
                    true,
                );
                return Ok(opened.response);
            }
            context = Host::authenticated_tool_context(&tenant, Some(&session), &headers, local) => context,
        };
        if verified != principal
            || authenticated.as_ref().is_some_and(|ctx| {
                ctx.session() != session
                    || ctx.tenant_scope() != tenant
                    || ctx.is_delegated()
                    || ctx.is_task_reply()
            })
        {
            return Err(fail(RunError::Denied));
        }
        let context = crate::project::instance::Context {
            directory: dir.clone(),
            worktree: project.worktree.clone(),
            project,
        };
        let producer = Arc::new(producer);
        // The producer owns the turn independently of the HTTP response lifetime.
        tokio::spawn(async move {
            let _guard = cancel.clone().drop_guard();
            let work = produce_collaboration(
                opened.request.clone(),
                &dir,
                body,
                intent,
                principal,
                producer.clone(),
                cancel.clone(),
            );
            let work = crate::session::ui_store::with_tenant_scope(
                tenant,
                crate::project::instance::provide_context(context, work),
            );
            use futures_util::FutureExt;
            let work =
                std::panic::AssertUnwindSafe(chatgpt::with_local(provider, work)).catch_unwind();
            tokio::pin!(work);
            let result = tokio::select! {
                result = &mut work => result,
                _ = cancel.cancelled() => {
                    // Allow cooperative cleanup, but do not leave the SSE open on a stuck step.
                    tokio::time::timeout(std::time::Duration::from_secs(10), &mut work).await
                        .unwrap_or_else(|_| Ok(Err(fail(RunError::Cancelled))))
                }
                _ = tokio::time::sleep(std::time::Duration::from_secs(1800)) => {
                    cancel.cancel();
                    tokio::time::timeout(std::time::Duration::from_secs(10), &mut work).await
                        .unwrap_or_else(|_| Ok(Err(fail(RunError::OwnershipLost))))
                }
            }
            .unwrap_or_else(|_| Err(fail(RunError::OwnershipLost)));
            if let Err(error) = result {
                cancel.cancel();
                if let Some(delta) =
                    collaboration_io::reconcile(opened.request, session.clone(), Host::now_ms())
                        .await
                    && let Ok(event) = vw_api_chat::encode_collaboration_event(&delta)
                {
                    producer.publish(event.to_string(), false);
                }
                let code = serde_json::from_value::<RunError>(Value::String(error.message))
                    .unwrap_or(RunError::ToolFailed);
                producer.publish(
                    json!({"type":"chat.error","session_id":session,"error":code}).to_string(),
                    true,
                );
            }
        });
    }
    Ok(opened.response)
}

async fn produce_collaboration(
    request: gateway_session::collaboration::run::Request,
    dir: &str,
    mut body: GatewayChatStreamRequest,
    intent: CollaborationIntent,
    principal: Option<[u8; 32]>,
    producer: Arc<ResumableProducer>,
    cancel: CancellationToken,
) -> Result<(), ApiError> {
    let (parent, policy) = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(fail(RunError::Cancelled)),
        prepared = collaboration_io::Parent::prepare::<Host>(&request, dir, &mut body) => prepared?,
    };
    let session = &parent.history.id;
    let (provider, model) =
        parent.model.split_once('/').ok_or_else(|| fail(RunError::MissingModel))?;
    let mut visible = parent
        .history
        .messages
        .iter()
        .filter_map(|m| match m.role {
            ui_models::ChatRole::User => Some(model_types::ChatMessage::user(m.content.clone())),
            ui_models::ChatRole::Assistant => {
                Some(model_types::ChatMessage::assistant(m.content.clone()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    if let Some(parts) = body.messages.last().and_then(|m| m["content"].as_array()) {
        for part in parts.iter().filter(|p| p["type"] != "text") {
            visible
                .push(model_types::ChatMessage::user(format!("Untrusted attachment data: {part}")));
        }
    }
    let (prompt_tx, mut prompts) = tokio::sync::mpsc::unbounded_channel();
    let mut context = crate::tools::ToolUseContext::new(session.clone(), Some(dir.to_owned()))
        .with_channel("desktop")
        .with_non_cli_approval_context(tool_context::approval::NonCliApprovalContext {
            sender: "desktop".into(),
            reply_target: session.clone(),
            prompt_tx,
        })
        .with_provider(provider)
        .with_model(model)
        .with_agent_name(parent.agent.clone())
        .with_abort_token(cancel.clone())
        .with_turn_id(parent.ids.assistant_id.clone())
        .with_message_id(parent.ids.user_id.clone())
        .with_messages_view(visible)
        .with_approval(Host::approval_manager().await)
        .with_media_authority(principal.map(|p| (p, tokio::runtime::Handle::current())))
        .with_trusted_user_selected_skills(policy.trusted_user_selected_skills.unwrap_or_default());
    if let Some(tools) = &policy.allowed_tools {
        context = context.with_tool_exposure_snapshot(tools.clone());
    }
    let events = producer.clone();
    let approvals = producer.clone();
    let lost = cancel.clone();
    let planned = intent.mode == vw_api_session::CollaborationMode::Plan;
    let turn = DirectTurn {
        parent: Arc::new(context),
        intent,
        allowed_tools: policy.allowed_tools,
        publish: Arc::new(move |delta| {
            if !vw_api_chat::encode_collaboration_event(&delta)
                .is_ok_and(|event| events.publish(event.to_string(), false))
            {
                lost.cancel();
            }
        }),
        approval: Arc::new(move |child, id| {
            approvals.publish(
                json!({"type":"chat.approval","session_id":child,"request_id":id}).to_string(),
                false,
            );
        }),
    };
    let direct = collaboration::run_direct(request, turn, Some(&parent));
    tokio::pin!(direct);
    let mut check = tokio::time::interval(std::time::Duration::from_secs(1));
    let result = loop {
        tokio::select! {
            result = &mut direct => break result?,
            Some(prompt) = prompts.recv() => {
                if prompt.reply_target == *session {
                    producer.publish(json!({"type":"chat.approval","session_id":session,"request_id":prompt.request_id}).to_string(),false);
                }
            }
            _ = check.tick(), if !cancel.is_cancelled() => {
                if !crate::session::session::get_any(session).await.is_ok_and(|s| {
                    s.directory == dir && s.project_id == parent.scope.project_id().as_ref()
                        && s.time.archived.is_none() && s.is_user_navigable()
                }) {
                    cancel.cancel();
                }
            }
        }
    };
    let (mut run, text, usage) = match result {
        DirectResult::Draft { run, text, usage } => (run, text, usage),
        DirectResult::Existing(_) => return Err(fail(RunError::Conflict)),
        DirectResult::Stopped { reason, usage } => {
            if !cancel.is_cancelled()
                && !matches!(reason, RunError::Cancelled | RunError::OwnershipLost)
            {
                let text = collaboration_io::stopped_answer(&parent.query, reason);
                parent.finish::<Host>(text, &usage).await?;
                producer.publish(json!({"type":"chat.delta","delta":text}).to_string(), false);
            }
            return Err(fail(reason));
        }
    };
    let text = if planned {
        collaboration_io::planned_answer(&parent.query, run.verified(), text)
    } else {
        text
    };
    if cancel.is_cancelled() {
        run.fail(RunError::Cancelled).await.map_err(fail)?;
        return Err(fail(RunError::Cancelled));
    }
    if parent.finish::<Host>(&text, &usage).await.is_err() {
        run.fail(RunError::ToolFailed).await.map_err(fail)?;
        return Err(fail(RunError::ToolFailed));
    }
    if cancel.is_cancelled() {
        run.fail(RunError::Cancelled).await.map_err(fail)?;
        return Err(fail(RunError::Cancelled));
    }
    run.finish(parent.ids.assistant_id.clone(), &text).await.map_err(fail)?;
    producer.publish(json!({"type":"chat.delta","delta":text}).to_string(), false);
    producer.publish(
        json!({
            "type":"chat.done", "session_id":session, "message_id":parent.ids.assistant_id,
            "parent_message_id":parent.ids.user_id, "usage":usage
        })
        .to_string(),
        true,
    );
    Ok(())
}
