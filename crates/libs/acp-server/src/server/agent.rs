//! ACP `Agent` trait 的会话生命周期实现。

use std::cell::OnceCell;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;

use agent_client_protocol::{
    Agent, AgentCapabilities, AgentSideConnection, AuthenticateRequest, AuthenticateResponse,
    CancelNotification, Client, ConfigOptionUpdate, ContentBlock, ContentChunk, Error,
    InitializeRequest, InitializeResponse, LoadSessionRequest, LoadSessionResponse,
    McpCapabilities, NewSessionRequest, NewSessionResponse, PermissionOption, PermissionOptionKind,
    PromptRequest, PromptResponse, ProtocolVersion, RequestPermissionOutcome,
    RequestPermissionRequest, Result, SessionConfigOption, SessionConfigOptionCategory,
    SessionConfigSelectOption, SessionModelState, SessionNotification, SessionUpdate,
    SetSessionConfigOptionRequest, SetSessionConfigOptionResponse, SetSessionModelRequest,
    SetSessionModelResponse, StopReason, TextContent, ToolCallUpdate, ToolCallUpdateFields,
};
use parking_lot::Mutex;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};

use super::backend::{
    BackendError, BackendPermissionOptionKind, BackendPermissionRequest, BackendSession,
    SessionBackend,
};
use super::content::prompt_content;
use super::events::{
    BackendEvent, BackendTermination, NoopUpdateSink, SessionUpdateSink, session_update,
};
use super::mounts::{BackendMountRequest, capabilities_meta, response_meta};
use super::state::{ConnectionState, SessionBinding};

/// 可注入宿主后端的 ACP Agent。
pub struct VibeWindowAgent<B> {
    backend: B,
    state: Mutex<ConnectionState>,
    updates: Rc<dyn SessionUpdateSink>,
}

impl<B> VibeWindowAgent<B>
where
    B: SessionBackend,
{
    /// 创建一条尚未初始化的 Agent 连接状态。
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            state: Mutex::new(ConnectionState::default()),
            updates: Rc::new(NoopUpdateSink),
        }
    }

    /// 创建带有可注入 `session/update` 输出端的 Agent。
    pub fn with_update_sink(backend: B, updates: impl SessionUpdateSink) -> Self {
        Self { backend, state: Mutex::new(ConnectionState::default()), updates: Rc::new(updates) }
    }

    /// 返回当前连接中的会话绑定快照。
    pub fn session_binding(&self, session_id: &str) -> Option<SessionBinding> {
        self.state.lock().binding(session_id)
    }

    fn ensure_initialized(&self) -> Result<()> {
        if self.state.lock().initialized() {
            return Ok(());
        }
        Err(protocol_error(
            Error::invalid_request(),
            "ACP connection must be initialized before session operations",
        ))
    }

    fn register_session(
        &self,
        session: BackendSession,
        expected_cwd: &Path,
        reload: bool,
    ) -> Result<String> {
        let actual_cwd = canonical_directory(&session.cwd)?;
        if actual_cwd != expected_cwd {
            return Err(protocol_error(
                Error::invalid_params(),
                format!(
                    "backend session {} belongs to {}, not {}",
                    session.id,
                    actual_cwd.display(),
                    expected_cwd.display()
                ),
            ));
        }
        if session.id.trim().is_empty() {
            return Err(protocol_error(
                Error::internal_error(),
                "backend returned an empty session id",
            ));
        }

        let id = session.id;
        let binding = SessionBinding::new(id.clone(), actual_cwd, session.history);
        if reload {
            self.state.lock().replace_binding(id.clone(), binding);
            return Ok(id);
        }
        self.state.lock().insert(id.clone(), binding).map_err(|_| {
            protocol_error(
                Error::invalid_request(),
                format!("session is already bound to this connection: {id}"),
            )
        })?;
        Ok(id)
    }

    async fn send_update(&self, session_id: &str, update: SessionUpdate) -> Result<()> {
        self.updates.send(SessionNotification::new(session_id.to_string(), update)).await
    }

    async fn request_permission(&self, session_id: &str, request: BackendPermissionRequest) {
        let allowed_ids: Vec<_> = request.options.iter().map(|option| option.id.clone()).collect();
        let tool_call = ToolCallUpdate::new(
            request.call_id,
            ToolCallUpdateFields::new().title(request.title).raw_input(request.raw_input),
        );
        let options = request
            .options
            .into_iter()
            .map(|option| {
                PermissionOption::new(
                    option.id,
                    option.name,
                    match option.kind {
                        BackendPermissionOptionKind::AllowOnce => PermissionOptionKind::AllowOnce,
                        BackendPermissionOptionKind::RejectOnce => PermissionOptionKind::RejectOnce,
                    },
                )
            })
            .collect();
        let mut response_tx = request.response;
        let permission = self.updates.request_permission(RequestPermissionRequest::new(
            session_id.to_string(),
            tool_call,
            options,
        ));
        let result = tokio::select! {
            result = permission => result,
            () = response_tx.closed() => return,
        };
        let selected = match result {
            Ok(response) => match response.outcome {
                RequestPermissionOutcome::Selected(selected) => {
                    let id = selected.option_id.0.to_string();
                    allowed_ids.contains(&id).then_some(id)
                }
                RequestPermissionOutcome::Cancelled => None,
                _ => None,
            },
            Err(_) => None,
        };
        let _ = response_tx.send(selected);
    }

    async fn select_model(
        &self,
        session_id: &str,
        model_id: &str,
    ) -> Result<Vec<SessionConfigOption>> {
        self.ensure_initialized()?;
        if self.state.lock().binding(session_id).is_none() {
            return Err(Error::resource_not_found(Some(session_id.to_string())));
        }
        let models = self
            .backend
            .set_session_model(session_id, model_id)
            .await
            .map_err(map_backend_error)?;
        let options = model_config_options(Some(&models)).unwrap_or_default();
        self.send_update(
            session_id,
            SessionUpdate::ConfigOptionUpdate(ConfigOptionUpdate::new(options.clone())),
        )
        .await?;
        Ok(options)
    }
}

fn model_config_options(models: Option<&SessionModelState>) -> Option<Vec<SessionConfigOption>> {
    models.map(|models| {
        vec![
            SessionConfigOption::select(
                "model",
                "Model",
                models.current_model_id.0.to_string(),
                models
                    .available_models
                    .iter()
                    .map(|model| {
                        SessionConfigSelectOption::new(
                            model.model_id.0.to_string(),
                            model.name.clone(),
                        )
                        .description(model.description.clone())
                    })
                    .collect::<Vec<_>>(),
            )
            .category(SessionConfigOptionCategory::Model),
        ]
    })
}

struct PromptScope<'a> {
    state: &'a Mutex<ConnectionState>,
    session_id: String,
    completed: bool,
}

impl Drop for PromptScope<'_> {
    fn drop(&mut self) {
        if !self.completed {
            self.state.lock().cancel_prompt(&self.session_id);
        }
        self.state.lock().finish_prompt(&self.session_id);
    }
}

fn protocol_error(error: Error, message: impl Into<String>) -> Error {
    error.data(serde_json::json!({ "reason": message.into() }))
}

pub(crate) fn canonical_directory(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        return Err(protocol_error(
            Error::invalid_params(),
            format!("session cwd must be absolute: {}", path.display()),
        ));
    }
    let canonical = std::fs::canonicalize(path).map_err(|error| {
        protocol_error(
            Error::invalid_params(),
            format!("session cwd is unavailable ({}): {error}", path.display()),
        )
    })?;
    if !canonical.is_dir() {
        return Err(protocol_error(
            Error::invalid_params(),
            format!("session cwd is not a directory: {}", canonical.display()),
        ));
    }
    Ok(canonical)
}

fn map_backend_error(error: BackendError) -> Error {
    match error {
        BackendError::NotFound(session_id) => Error::resource_not_found(Some(session_id)),
        BackendError::OwnershipMismatch(message) | BackendError::InvalidRequest(message) => {
            protocol_error(Error::invalid_params(), message)
        }
        BackendError::Internal(message) => protocol_error(Error::internal_error(), message),
    }
}

fn stop_reason(termination: BackendTermination) -> StopReason {
    match termination {
        BackendTermination::EndTurn => StopReason::EndTurn,
        BackendTermination::MaxTokens => StopReason::MaxTokens,
        BackendTermination::MaxTurnRequests => StopReason::MaxTurnRequests,
        BackendTermination::Refusal => StopReason::Refusal,
        BackendTermination::Cancelled => StopReason::Cancelled,
    }
}

#[async_trait::async_trait(?Send)]
impl<B> Agent for VibeWindowAgent<B>
where
    B: SessionBackend,
{
    async fn initialize(&self, _args: InitializeRequest) -> Result<InitializeResponse> {
        if !self.state.lock().initialize() {
            return Err(protocol_error(
                Error::invalid_request(),
                "ACP connection is already initialized",
            ));
        }
        Ok(InitializeResponse::new(ProtocolVersion::V1)
            .meta(capabilities_meta(
                self.backend.supports_skill_mounts(),
                self.backend.supports_mount_updates(),
            ))
            .agent_capabilities(
                AgentCapabilities::new()
                    .load_session(self.backend.supports_session_load())
                    .mcp_capabilities(
                        McpCapabilities::new()
                            .http(self.backend.supports_mcp_servers())
                            .sse(self.backend.supports_mcp_servers()),
                    ),
            ))
    }

    async fn authenticate(&self, _args: AuthenticateRequest) -> Result<AuthenticateResponse> {
        Err(Error::method_not_found())
    }

    async fn new_session(&self, args: NewSessionRequest) -> Result<NewSessionResponse> {
        self.ensure_initialized()?;
        let cwd = canonical_directory(&args.cwd)?;
        let request = BackendMountRequest::parse(args.meta.as_ref(), args.mcp_servers)?;
        let mounted = self
            .backend
            .create_session_with_mounts(cwd.clone(), request)
            .await
            .map_err(map_backend_error)?;
        let meta = response_meta(&mounted.mounts)?;
        let session = mounted.session;
        let models = self.backend.session_models(&session.id).await.map_err(map_backend_error)?;
        let options = model_config_options(models.as_ref());
        let session_id = self.register_session(session, &cwd, false)?;
        Ok(NewSessionResponse::new(session_id).models(models).config_options(options).meta(meta))
    }

    async fn load_session(&self, args: LoadSessionRequest) -> Result<LoadSessionResponse> {
        self.ensure_initialized()?;
        let cwd = canonical_directory(&args.cwd)?;
        let session_id = args.session_id.0.as_ref();
        {
            let mut state = self.state.lock();
            if state.binding(session_id).is_some_and(|binding| binding.cwd() != cwd) {
                return Err(protocol_error(
                    Error::invalid_params(),
                    "session cwd does not match its binding",
                ));
            }
            if !state.reserve_prompt(session_id) {
                return Err(protocol_error(Error::invalid_request(), "session is busy"));
            }
        }
        let _scope =
            PromptScope { state: &self.state, session_id: session_id.to_string(), completed: true };
        let request = BackendMountRequest::parse(args.meta.as_ref(), args.mcp_servers)?;
        let mounted = self
            .backend
            .load_session_with_mounts(session_id, cwd.clone(), request)
            .await
            .map_err(map_backend_error)?;
        let meta = response_meta(&mounted.mounts)?;
        let session = mounted.session;
        let history = session.history.clone();
        if session.id != session_id {
            return Err(protocol_error(
                Error::internal_error(),
                "backend returned a different session id",
            ));
        }
        let models = self.backend.session_models(session_id).await.map_err(map_backend_error)?;
        let options = model_config_options(models.as_ref());
        self.register_session(session, &cwd, true)?;
        for entry in history {
            let chunk = ContentChunk::new(ContentBlock::Text(TextContent::new(entry.text)));
            let update = match entry.role {
                super::backend::BackendRole::User => SessionUpdate::UserMessageChunk(chunk),
                super::backend::BackendRole::Assistant => SessionUpdate::AgentMessageChunk(chunk),
            };
            self.send_update(session_id, update).await?;
        }
        Ok(LoadSessionResponse::new().models(models).config_options(options).meta(meta))
    }

    async fn set_session_model(
        &self,
        args: SetSessionModelRequest,
    ) -> Result<SetSessionModelResponse> {
        self.select_model(args.session_id.0.as_ref(), args.model_id.0.as_ref()).await?;
        Ok(SetSessionModelResponse::new())
    }

    async fn set_session_config_option(
        &self,
        args: SetSessionConfigOptionRequest,
    ) -> Result<SetSessionConfigOptionResponse> {
        self.ensure_initialized()?;
        if args.config_id.0.as_ref() != "model" {
            return Err(protocol_error(Error::invalid_params(), "unknown session config option"));
        }
        let value = match args.value {
            agent_client_protocol::SessionConfigOptionValue::ValueId { value } => value,
            _ => {
                return Err(protocol_error(
                    Error::invalid_params(),
                    "model session config requires a string value",
                ));
            }
        };
        let options = self.select_model(args.session_id.0.as_ref(), value.0.as_ref()).await?;
        Ok(SetSessionConfigOptionResponse::new(options))
    }

    async fn prompt(&self, args: PromptRequest) -> Result<PromptResponse> {
        self.ensure_initialized()?;
        let session_id = args.session_id.0.to_string();
        if self.state.lock().binding(&session_id).is_none() {
            return Err(Error::resource_not_found(Some(session_id)));
        }
        let prompt = prompt_content(args.prompt)?;
        if !self.state.lock().reserve_prompt(&session_id) {
            return Err(protocol_error(
                Error::invalid_request(),
                format!("a prompt is already active for session {session_id}"),
            ));
        }
        let mut scope =
            PromptScope { state: &self.state, session_id: session_id.clone(), completed: false };
        let mut prompt =
            self.backend.start_prompt(&session_id, prompt).await.map_err(map_backend_error)?;
        self.state.lock().attach_cancel(&session_id, prompt.cancel.clone());

        let mut writes_open = true;
        let mut host_write_reply: Option<Pin<Box<dyn Future<Output = ()> + '_>>> = None;
        let mut permissions_open = true;
        let mut permission_reply: Option<Pin<Box<dyn Future<Output = ()> + '_>>> = None;
        loop {
            tokio::select! {
                event = prompt.events.recv() => {
                    let Some(event) = event else {
                        return Err(protocol_error(
                            Error::internal_error(),
                            "backend prompt stream closed before a terminal event",
                        ));
                    };
                    match event {
                        BackendEvent::Terminal(termination) => {
                            scope.completed = true;
                            return Ok(PromptResponse::new(stop_reason(termination)));
                        }
                        BackendEvent::Error(error) => {
                            scope.completed = true;
                            return Err(protocol_error(Error::internal_error(), error));
                        }
                        event => {
                            if let Some(update) = session_update(event)? {
                                self.send_update(&session_id, update).await?;
                            }
                        }
                    }
                }
                write = prompt.host_writes.recv(), if writes_open && host_write_reply.is_none() => {
                    match write {
                        Some(write) => {
                            let session_id = session_id.clone();
                            host_write_reply = Some(Box::pin(async move {
                                let mut response = write.response;
                                let request = self.updates.write_text_file(
                                    agent_client_protocol::WriteTextFileRequest::new(session_id, write.path, write.content)
                                );
                                tokio::select! {
                                    biased;
                                    () = response.closed() => {},
                                    result = request => {
                                        let result = result.map(|_| ()).map_err(|_| BackendError::Internal("Host filesystem rejected the write".into()));
                                        let _ = response.send(result);
                                    }
                                }
                            }));
                        }
                        None => writes_open = false,
                    }
                }
                () = async { host_write_reply.as_mut().expect("pending host write").await }, if host_write_reply.is_some() => {
                    host_write_reply = None;
                }
                permission = prompt.permissions.recv(), if permissions_open && permission_reply.is_none() => {
                    match permission {
                        Some(request) => permission_reply = Some(Box::pin(self.request_permission(&session_id, request))),
                        None => permissions_open = false,
                    }
                }
                () = async { permission_reply.as_mut().expect("pending permission reply").await }, if permission_reply.is_some() => {
                    permission_reply = None;
                }
            }
        }
    }

    async fn ext_method(
        &self,
        args: agent_client_protocol::ExtRequest,
    ) -> Result<agent_client_protocol::ExtResponse> {
        self.ensure_initialized()?;
        if args.method.as_ref() != acp_types::session_mounts::SET_SESSION_MOUNTS_METHOD {
            return Err(Error::method_not_found());
        }
        let request: acp_types::SetSessionMountsRequest = serde_json::from_str(args.params.get())
            .map_err(|_| {
            protocol_error(Error::invalid_params(), "invalid mount replacement")
        })?;
        let id = request.session_id.to_string();
        {
            let mut state = self.state.lock();
            if state.binding(&id).is_none() {
                return Err(Error::resource_not_found(Some(id)));
            }
            if !state.reserve_prompt(&id) {
                return Err(protocol_error(Error::invalid_request(), "session is busy"));
            }
        }
        let _scope = PromptScope { state: &self.state, session_id: id, completed: true };
        let response = self.backend.set_session_mounts(request).await.map_err(map_backend_error)?;
        let raw =
            serde_json::value::to_raw_value(&response).map_err(|_| Error::internal_error())?;
        Ok(agent_client_protocol::ExtResponse::new(raw.into()))
    }

    async fn cancel(&self, args: CancelNotification) -> Result<()> {
        self.ensure_initialized()?;
        self.state.lock().cancel_prompt(args.session_id.0.as_ref());
        Ok(())
    }
}

pub(crate) struct ConnectionUpdateSink {
    connection: Rc<OnceCell<AgentSideConnection>>,
}

#[async_trait::async_trait(?Send)]
impl SessionUpdateSink for ConnectionUpdateSink {
    async fn send(&self, notification: SessionNotification) -> Result<()> {
        let connection = self.connection.get().ok_or_else(|| {
            protocol_error(Error::internal_error(), "ACP connection is not ready")
        })?;
        Client::session_notification(connection, notification).await
    }

    async fn write_text_file(
        &self,
        request: agent_client_protocol::WriteTextFileRequest,
    ) -> Result<agent_client_protocol::WriteTextFileResponse> {
        let connection = self.connection.get().ok_or_else(Error::internal_error)?;
        Client::write_text_file(connection, request).await
    }

    async fn request_permission(
        &self,
        request: RequestPermissionRequest,
    ) -> Result<agent_client_protocol::RequestPermissionResponse> {
        let connection = self.connection.get().ok_or_else(|| {
            protocol_error(Error::internal_error(), "ACP connection is not ready")
        })?;
        Client::request_permission(connection, request).await
    }
}

/// 使用可注入 Tokio reader/writer 运行纯 JSON-RPC Agent 传输。
pub async fn serve_with_io<B, R, W>(backend: B, reader: R, writer: W) -> Result<()>
where
    B: SessionBackend,
    R: AsyncRead + Unpin + 'static,
    W: AsyncWrite + Unpin + 'static,
{
    serve_agent_with_io(reader, writer, |updates| {
        VibeWindowAgent::with_update_sink(backend, updates)
    })
    .await
}

pub(crate) async fn serve_agent_with_io<A, R, W>(
    reader: R,
    writer: W,
    make_agent: impl FnOnce(ConnectionUpdateSink) -> A,
) -> Result<()>
where
    A: Agent + 'static,
    R: AsyncRead + Unpin + 'static,
    W: AsyncWrite + Unpin + 'static,
{
    tokio::task::LocalSet::new()
        .run_until(async move {
            let connection = Rc::new(OnceCell::new());
            let agent = make_agent(ConnectionUpdateSink { connection: Rc::clone(&connection) });
            let (client, io_task) =
                AgentSideConnection::new(agent, writer.compat_write(), reader.compat(), |future| {
                    tokio::task::spawn_local(future);
                });
            connection.set(client).map_err(|_| {
                protocol_error(Error::internal_error(), "ACP connection was initialized twice")
            })?;
            io_task.await
        })
        .await
}

#[cfg(test)]
#[path = "permission_tests.rs"]
mod permission_tests;
