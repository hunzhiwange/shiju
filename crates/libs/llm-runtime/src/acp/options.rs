use acp_types::{AcpSessionOptions, AuthPolicy, NonInteractivePermissionPolicy, PermissionMode};
#[derive(Clone, PartialEq, Eq)]
pub struct ParsedAcpOptions<S> {
    pub runtime_identity: Option<String>,
    pub desktop_workspace: Option<std::path::PathBuf>,
    pub skill_mounts: Vec<acp_types::SessionSkillMount>,
    pub skill_view: Option<S>,
    pub mcp_servers: Vec<agent_client_protocol::McpServer>,
    pub workflow_mcp: Option<agent_client_protocol::McpServerHttp>,
    pub permission_mode: Option<PermissionMode>,
    pub full_access: bool,
    pub non_interactive_permissions: Option<NonInteractivePermissionPolicy>,
    pub auth_policy: Option<AuthPolicy>,
    pub session_mode: Option<String>,
    pub claude_settings: acp_client::ClaudeSessionSettings,
    pub session_options: Option<AcpSessionOptions>,
    pub session_config_options: Vec<(String, String)>,
}

impl<S> std::fmt::Debug for ParsedAcpOptions<S> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ParsedAcpOptions")
            .field("mcp_server_count", &self.mcp_servers.len())
            .field("permission_mode", &self.permission_mode)
            .field("full_access", &self.full_access)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcpReplayStrategy {
    Discard,
    Full,
    Summary,
    Recent,
}

impl<S> Default for ParsedAcpOptions<S> { fn default() -> Self { Self { runtime_identity: Default::default(), desktop_workspace: Default::default(), skill_mounts: Default::default(), skill_view: Default::default(), mcp_servers: Default::default(), workflow_mcp: Default::default(), permission_mode: Default::default(), full_access: Default::default(), non_interactive_permissions: Default::default(), auth_policy: Default::default(), session_mode: Default::default(), claude_settings: Default::default(), session_options: Default::default(), session_config_options: Default::default() } } }
