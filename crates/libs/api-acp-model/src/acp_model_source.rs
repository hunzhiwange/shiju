//! ACP execution chooses its model independently of the CLI key and tool permissions.
use serde::{Deserialize, Serialize};

/// Wire default; new sessions choose the client model only when the CLI supports it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpModelSource {
    #[default]
    SessionModel,
    /// Configuration on the host executing the CLI, never the desktop host implicitly.
    CliLocal,
}

/// Persist only model identity; credentials remain in the existing Provider store.
/// Changing the source or model after the first turn requires a new conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpSessionModelSelection {
    #[serde(default)]
    pub source: AcpModelSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    /// Preserve the complete provider/model reference, including any model path segments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// Public refusal categories carry no credentials or upstream payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpModelSourceRejectionReason {
    UnsupportedCli,
    UnsupportedProtocol,
    UnsupportedModelCapability,
    ModelUnavailable,
    MissingCredentials,
}

impl AcpModelSourceRejectionReason {
    /// Public message shared by HTTP and stream errors and the desktop translation keys.
    pub const fn message(self) -> &'static str {
        match self {
            Self::UnsupportedCli => "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体",
            Self::UnsupportedProtocol => "此 ACP 不支持所选连接的模型协议，请更换模型或连接",
            Self::UnsupportedModelCapability => "所选模型缺少 ACP 所需的工具调用能力，请更换模型",
            Self::ModelUnavailable => "所选模型不可用或已禁用",
            Self::MissingCredentials => "所选供应商缺少有效凭据，请在供应商设置中重新授权或配置密钥",
        }
    }
}

/// Advertise only verified support; omission never implies support or account fallback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AcpModelSourceCapability {
    Supported { source: AcpModelSource },
    Unsupported { source: AcpModelSource, reason: AcpModelSourceRejectionReason },
}

/// Non-secret desktop selection; tool permissions and agent binding remain unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpModelSourceUpdate {
    pub agent: String,
    pub selection: AcpSessionModelSelection,
}
