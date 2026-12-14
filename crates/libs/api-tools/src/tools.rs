use vw_api_transport::id::ToolId;
use serde::{Deserialize, Serialize};
use serde_json::Value;

fn default_strict_tool_schema() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ToolIdentityWire")]
pub struct ToolIdentity {
    pub namespace: Option<String>,
    pub name: String,
}

#[derive(Deserialize)]
struct ToolIdentityWire {
    namespace: Option<String>,
    name: String,
}

impl TryFrom<ToolIdentityWire> for ToolIdentity {
    type Error = String;

    fn try_from(value: ToolIdentityWire) -> Result<Self, Self::Error> {
        Self::new(value.namespace, value.name)
    }
}

impl ToolIdentity {
    pub fn new(namespace: Option<String>, name: impl Into<String>) -> Result<Self, String> {
        let identity = Self { namespace, name: name.into() };
        identity.validate()?;
        Ok(identity)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.namespace.as_ref().is_some_and(|name| name.trim().is_empty())
        {
            return Err("tool identity must not be empty".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolSource {
    #[default]
    Builtin,
    Mcp,
    Client,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolExposure {
    #[default]
    Direct,
    Deferred,
    DirectModelOnly,
    DeferredModelOnly,
    CodeModeOnly,
    Hidden,
}

impl ToolExposure {
    pub fn is_direct(self) -> bool {
        matches!(self, Self::Direct | Self::DirectModelOnly)
    }

    pub fn is_deferred(self) -> bool {
        matches!(self, Self::Deferred | Self::DeferredModelOnly)
    }

    pub fn is_available_in_code_mode(self) -> bool {
        matches!(self, Self::Direct | Self::Deferred | Self::CodeModeOnly)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DynamicToolRegistration {
    Function(ToolSpecDto),
    Namespace { name: String, description: String, tools: Vec<ToolSpecDto> },
}

impl DynamicToolRegistration {
    pub fn validate(&self) -> Result<(), String> {
        let (namespace, tools) = match self {
            Self::Function(tool) => (None, std::slice::from_ref(tool)),
            Self::Namespace { name, tools, .. } => {
                if name.trim().is_empty() || reserved_tool_name(name) || tools.is_empty() {
                    return Err("invalid dynamic tool namespace".into());
                }
                (Some(name), tools.as_slice())
            }
        };
        let mut ids = std::collections::BTreeSet::new();
        let mut identities = std::collections::BTreeSet::new();
        for tool in tools {
            tool.identity.validate()?;
            if tool.source != ToolSource::Client
                || tool.id.0.as_str().trim().is_empty()
                || reserved_tool_name(tool.id.0.as_str())
                || reserved_tool_name(&tool.identity.name)
                || tool.identity.namespace.as_deref().is_some_and(reserved_tool_name)
                || !tool.aliases.is_empty()
                || !tool.input_schema.is_object()
            {
                return Err("invalid client tool registration".into());
            }
            if namespace
                .is_some_and(|namespace| tool.identity.namespace.as_ref() != Some(namespace))
            {
                return Err("tool identity does not match its namespace".into());
            }
            if !ids.insert(tool.id.0.as_str())
                || !identities.insert((&tool.identity.namespace, &tool.identity.name))
            {
                return Err("duplicate dynamic tool ID or identity".into());
            }
        }
        Ok(())
    }
}

fn reserved_tool_name(name: &str) -> bool {
    matches!(name, "tool_search" | "exec" | "wait")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DynamicToolCallRequest {
    pub call_id: String,
    pub turn_id: String,
    pub tool_id: ToolId,
    pub identity: ToolIdentity,
    pub arguments: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DynamicToolResponse {
    pub success: bool,
    pub content: Vec<DynamicToolContent>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DynamicToolContent {
    Text { text: String },
    Image { image_url: String },
    Audio { audio_url: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSpecDto {
    pub identity: ToolIdentity,
    pub source: ToolSource,
    pub exposure: ToolExposure,
    pub id: ToolId,
    pub display_name: String,
    pub description: String,
    pub input_schema: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub destructive: bool,
    #[serde(default)]
    pub concurrency_safe: bool,
    #[serde(default)]
    pub requires_user_interaction: bool,
    #[serde(default = "default_strict_tool_schema")]
    pub strict: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListToolSpecsResponse {
    pub items: Vec<ToolSpecDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionMcpToolsQuery {
    pub directory: Option<String>,
    pub session_id: Option<String>,
    pub agent: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionMcpTool {
    pub id: String,
    pub display_name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolUseDto {
    pub id: String,
    pub tool_id: ToolId,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub arguments: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructuredPatchHunkDto {
    pub header: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_start: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_lines: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_start: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_lines: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RenderHintDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub metadata: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PermissionRequestDto {
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_input: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToolResultContentDto {
    Text { text: String },
    Json { value: Value },
    StructuredPatch { hunks: Vec<StructuredPatchHunkDto> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolResultDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_id: Option<ToolId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub success: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub content: Vec<ToolResultContentDto>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub model_result: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_hint: Option<RenderHintDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_request: Option<PermissionRequestDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context_updates: Vec<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_messages: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry: Option<Value>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DynamicToolHostBinding {
    pub host_id: String,
    pub binding_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplaceDynamicToolsRequest {
    pub tools: Vec<DynamicToolRegistration>,
    #[serde(default)]
    pub persist: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplaceDynamicToolsResponse {
    pub version: u64,
}
