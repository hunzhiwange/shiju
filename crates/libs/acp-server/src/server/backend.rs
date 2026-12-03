//! 宿主无关的 ACP 会话后端边界。

use std::path::PathBuf;

use agent_client_protocol::{McpServer, SessionModelState};
use async_trait::async_trait;
use std::sync::Arc;

use super::content::PromptContent;
use super::events::BackendEvent;

/// 后端可呈现的权限选项类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendPermissionOptionKind {
    /// 仅允许本次调用。
    AllowOnce,
    /// 仅拒绝本次调用。
    RejectOnce,
}

/// 后端提交给 ACP 客户端的权限选项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendPermissionOption {
    /// 仅在本次请求内唯一的选项 ID。
    pub id: String,
    /// 用户可读名称。
    pub name: String,
    /// 选项语义。
    pub kind: BackendPermissionOptionKind,
}

/// 单个后端权限请求及其一次性响应通道。
#[derive(Debug)]
pub struct BackendPermissionRequest {
    /// 原生审批请求 ID。
    pub request_id: String,
    /// 稳定工具调用 ID。
    pub call_id: String,
    /// 用户可读工具标题。
    pub title: String,
    /// 已由原生工具边界脱敏的输入。
    pub raw_input: serde_json::Value,
    /// 本次请求允许返回的选项。
    pub options: Vec<BackendPermissionOption>,
    /// 客户端选择；`None` 表示取消或任何异常退出。
    pub response: tokio::sync::oneshot::Sender<Option<String>>,
}

/// 协议中立的历史消息角色。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendRole {
    /// 用户消息。
    User,
    /// 助手消息。
    Assistant,
}

/// 可由协议层安全重放的文本历史项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendHistoryEntry {
    /// 消息角色。
    pub role: BackendRole,
    /// 文本内容。
    pub text: String,
}

/// 后端返回的稳定会话身份、作用域和历史。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendSession {
    /// 宿主原生会话 ID。
    pub id: String,
    /// 会话所属的规范化工作目录。
    pub cwd: PathBuf,
    /// 已完成归属校验的历史。
    pub history: Vec<BackendHistoryEntry>,
}

/// Session plus the mount state actually activated by the backend.
#[derive(Debug, Clone)]
pub struct BackendMountedSession {
    pub session: BackendSession,
    pub mounts: acp_types::session_mounts::SetSessionMountsResponse,
}

/// 会话后端的分类错误。
#[derive(Debug, thiserror::Error)]
pub enum BackendError {
    /// 会话不存在。
    #[error("session not found: {0}")]
    NotFound(String),
    /// 会话不属于请求作用域。
    #[error("session ownership mismatch: {0}")]
    OwnershipMismatch(String),
    /// 请求参数不受后端支持。
    #[error("invalid backend request: {0}")]
    InvalidRequest(String),
    /// 后端内部错误。
    #[error("backend failure: {0}")]
    Internal(String),
}

/// 可重复调用的后端提示取消句柄。
pub trait BackendCancelHandle: Send + Sync + 'static {
    /// 首次实际取消返回 `true`。
    fn cancel(&self) -> bool;
}

/// A request to the currently connected client's policy-controlled filesystem.
/// The protocol layer binds the real session ID; backends cannot choose it.
pub struct BackendHostWrite {
    pub path: PathBuf,
    pub content: String,
    pub response: tokio::sync::oneshot::Sender<Result<(), BackendError>>,
}

/// 已启动的后端提示事件流。
pub struct BackendPrompt {
    /// 单生产者事件通道。
    pub events: tokio::sync::mpsc::UnboundedReceiver<BackendEvent>,
    /// 后端工具审批请求。
    pub permissions: tokio::sync::mpsc::UnboundedReceiver<BackendPermissionRequest>,
    pub host_writes: tokio::sync::mpsc::UnboundedReceiver<BackendHostWrite>,
    /// 幂等取消句柄。
    pub cancel: Arc<dyn BackendCancelHandle>,
}

impl BackendPrompt {
    /// 构造提示事件流。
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

    /// 为提示轮次附加权限请求通道。
    pub fn with_permissions(
        mut self,
        permissions: tokio::sync::mpsc::UnboundedReceiver<BackendPermissionRequest>,
    ) -> Self {
        self.permissions = permissions;
        self
    }
}

/// ACP Agent 侧依赖的最小宿主接口。
#[async_trait]
pub trait SessionBackend: Send + Sync + 'static {
    fn supports_session_load(&self) -> bool {
        true
    }

    fn supports_mcp_servers(&self) -> bool {
        true
    }

    /// Whether this backend prepares native session skill directories.
    fn supports_skill_mounts(&self) -> bool {
        false
    }

    /// Whether atomic complete mount replacement is available.
    fn supports_mount_updates(&self) -> bool {
        false
    }

    /// Replace only an owned idle session; failures retain the previous revision.
    async fn set_session_mounts(
        &self,
        _request: acp_types::SetSessionMountsRequest,
    ) -> Result<acp_types::SetSessionMountsResponse, BackendError> {
        Err(BackendError::InvalidRequest("mount updates are not supported by this backend".into()))
    }

    /// 返回会话实际使用的模型及可选目录；不支持选择时返回 `None`。
    async fn session_models(
        &self,
        _session_id: &str,
    ) -> Result<Option<SessionModelState>, BackendError> {
        Ok(None)
    }

    /// 更改后续提示使用的模型，并返回完整模型状态。
    async fn set_session_model(
        &self,
        _session_id: &str,
        _model_id: &str,
    ) -> Result<SessionModelState, BackendError> {
        Err(BackendError::InvalidRequest("model selection is not supported by this backend".into()))
    }

    /// 在规范化工作目录中创建原生会话。
    async fn create_session(&self, cwd: PathBuf) -> Result<BackendSession, BackendError>;

    /// 在规范化工作目录中创建带会话级 MCP 配置的原生会话。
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

    /// 在规范化工作目录作用域内加载原生会话。
    async fn load_session(
        &self,
        session_id: &str,
        cwd: PathBuf,
    ) -> Result<BackendSession, BackendError>;

    /// 在规范化目录作用域内加载并重建会话级 MCP 配置。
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

    /// Create within the backend's fixed tenant; audit directories before activating mounts.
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

    /// Load within the backend's tenant and directory scope. Implementations must check
    /// ownership before reading skill directories or connecting MCP servers, and return
    /// the actual restored selection when `request.skills` is absent.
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

    /// 启动一次提示轮次。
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
