use serde::{Deserialize, Serialize};

/// 曾写入配置的无效凭据占位符，用于拒绝把它作为实际密钥发送。
pub const OAUTH_DUMMY_KEY: &str = "vibewindow-oauth-dummy-key";

/// API Key 鉴权信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiInfo {
    pub key: String,
}

/// 存放在本地认证文件中的供应商 API 密钥。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Info {
    Api(ApiInfo),
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
