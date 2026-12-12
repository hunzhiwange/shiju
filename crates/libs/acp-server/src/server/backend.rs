use std::path::PathBuf;

use agent_client_protocol::{McpServer, SessionModelState};
use async_trait::async_trait;
use std::sync::Arc;

use super::content::PromptContent;
use super::events::BackendEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendPermissionOptionKind {
    AllowOnce,
    RejectOnce,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendPermissionOption {
    pub id: String,
    pub name: String,
    pub kind: BackendPermissionOptionKind,
}

#[derive(Debug)]
pub struct BackendPermissionRequest {
    pub request_id: String,
    pub call_id: String,
    pub title: String,
    pub raw_input: serde_json::Value,
    pub options: Vec<BackendPermissionOption>,
    pub response: tokio::sync::oneshot::Sender<Option<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendHistoryEntry {
    pub role: BackendRole,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendSession {
    pub id: String,
    pub cwd: PathBuf,
    pub history: Vec<BackendHistoryEntry>,
}

#[derive(Debug, Clone)]
pub struct BackendMountedSession {
    pub session: BackendSession,
    pub mounts: acp_types::session_mounts::SetSessionMountsResponse,
}

#[derive(Debug, thiserror::Error)]
pub enum BackendError {
    #[error("session not found: {0}")]
    NotFound(String),
    #[error("session ownership mismatch: {0}")]
    OwnershipMismatch(String),
    #[error("invalid backend request: {0}")]
    InvalidRequest(String),
    #[error("backend failure: {0}")]
    Internal(String),
}

pub trait BackendCancelHandle: Send + Sync + 'static {
    fn cancel(&self) -> bool;
}

pub struct BackendHostWrite {
    pub path: PathBuf,
    pub content: String,
    pub response: tokio::sync::oneshot::Sender<Result<(), BackendError>>,
}

pub struct BackendPrompt {
    pub events: tokio::sync::mpsc::UnboundedReceiver<BackendEvent>,
    pub permissions: tokio::sync::mpsc::UnboundedReceiver<BackendPermissionRequest>,
    pub host_writes: tokio::sync::mpsc::UnboundedReceiver<BackendHostWrite>,
    pub cancel: Arc<dyn BackendCancelHandle>,
}

impl BackendPrompt {
    pub fn new(
        events: tokio::sync::mpsc::UnboundedReceiver<BackendEvent>,
        cancel: Arc<dyn BackendCancelHandle>,
    ) -> Self {
        let (permissions, closed_permissions) = tokio::sync::mpsc::unbounded_channel();
        drop(permissions);
        let (writes, host_writes) = tokio::sync::mpsc::unbounded_channel();
        drop(writes);
        Self { events, permissions: closed_permissions, host_writes, cancel }
    }

    pub fn with_host_writes(
        mut self,
        requests: tokio::sync::mpsc::UnboundedReceiver<BackendHostWrite>,
    ) -> Self {
        self.host_writes = requests;
        self
    }

    pub fn with_permissions(
        mut self,
        permissions: tokio::sync::mpsc::UnboundedReceiver<BackendPermissionRequest>,
    ) -> Self {
        self.permissions = permissions;
        self
    }
}

#[async_trait]
pub trait SessionBackend: Send + Sync + 'static {
    fn supports_session_load(&self) -> bool {
        true
    }

    fn supports_mcp_servers(&self) -> bool {
        true
    }

    fn supports_skill_mounts(&self) -> bool {
        false
    }

    fn supports_mount_updates(&self) -> bool {
        false
    }

    async fn set_session_mounts(
        &self,
        _request: acp_types::SetSessionMountsRequest,
    ) -> Result<acp_types::SetSessionMountsResponse, BackendError> {
        Err(BackendError::InvalidRequest("mount updates are not supported by this backend".into()))
    }

    async fn session_models(
        &self,
        _session_id: &str,
    ) -> Result<Option<SessionModelState>, BackendError> {
        Ok(None)
    }

    async fn set_session_model(
        &self,
        _session_id: &str,
        _model_id: &str,
    ) -> Result<SessionModelState, BackendError> {
        Err(BackendError::InvalidRequest("model selection is not supported by this backend".into()))
    }

    async fn create_session(&self, cwd: PathBuf) -> Result<BackendSession, BackendError>;

    async fn create_session_with_mcp(
        &self,
        cwd: PathBuf,
        mcp_servers: Vec<McpServer>,
    ) -> Result<BackendSession, BackendError> {
        if !mcp_servers.is_empty() {
            return Err(BackendError::InvalidRequest(
                "MCP servers are not supported by this backend".to_string(),
            ));
        }
        self.create_session(cwd).await
    }

    async fn load_session(
        &self,
        session_id: &str,
        cwd: PathBuf,
    ) -> Result<BackendSession, BackendError>;

    async fn load_session_with_mcp(
        &self,
        session_id: &str,
        cwd: PathBuf,
        mcp_servers: Vec<McpServer>,
    ) -> Result<BackendSession, BackendError> {
        if !mcp_servers.is_empty() {
            return Err(BackendError::InvalidRequest(
                "MCP servers are not supported by this backend".to_string(),
            ));
        }
        self.load_session(session_id, cwd).await
    }

    async fn create_session_with_mounts(
        &self,
        cwd: PathBuf,
        request: super::mounts::BackendMountRequest,
    ) -> Result<BackendMountedSession, BackendError> {
        request.reject_unsupported_skills()?;
        let mounts = request.legacy_response()?;
        let session = self.create_session_with_mcp(cwd, request.mcp_servers).await?;
        Ok(BackendMountedSession { session, mounts })
    }

    async fn load_session_with_mounts(
        &self,
        session_id: &str,
        cwd: PathBuf,
        request: super::mounts::BackendMountRequest,
    ) -> Result<BackendMountedSession, BackendError> {
        request.reject_unsupported_skills()?;
        let mounts = request.legacy_response()?;
        let session = self.load_session_with_mcp(session_id, cwd, request.mcp_servers).await?;
        Ok(BackendMountedSession { session, mounts })
    }

    async fn start_prompt(
        &self,
        _session_id: &str,
        _prompt: Vec<PromptContent>,
    ) -> Result<BackendPrompt, BackendError> {
        Err(BackendError::InvalidRequest(
            "prompt execution is not implemented by this backend".to_string(),
        ))
    }
}
