//! API 错误响应的统一外层结构。

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 外层 API 错误响应体。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiErrorBody {
    /// 具体错误详情。
    pub error: ApiErrorDetail,
}

/// 统一的错误详情结构。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiErrorDetail {
    /// 稳定错误码，便于前后端约定处理逻辑。
    pub code: String,
    /// 人类可读的错误说明。
    pub message: String,
    /// 可选的结构化补充信息。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}
