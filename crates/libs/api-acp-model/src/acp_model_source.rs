use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpModelSource {
    #[default]
    SessionModel,
    CliLocal,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpSessionModelSelection {
    #[serde(default)]
    pub source: AcpModelSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AcpModelSourceCapability {
    Supported { source: AcpModelSource },
    Unsupported { source: AcpModelSource, reason: AcpModelSourceRejectionReason },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpModelSourceUpdate {
    pub agent: String,
    pub selection: AcpSessionModelSelection,
}

impl AcpModelSource {
    pub fn validate_native(
        self,
        backend: &str,
        selection: &crate::native_options::AcpNativeSelection,
    ) -> Result<(), crate::native_options::AcpNativeError> {
        use crate::native_options::AcpNativeError;
        if self != Self::CliLocal {
            return Err(AcpNativeError::SourceMismatch);
        }
        if selection.backend != backend {
            return Err(AcpNativeError::BackendMismatch);
        }
        selection.validate()
    }
}
