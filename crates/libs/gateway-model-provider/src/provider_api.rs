use model_types::{
    Info, ProviderConnectRequest, ProviderConnectResult, ProviderConnectionFlow,
    ProviderConnectionMethod, ProviderConnectionSummary,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::GatewayModelProviderClient;
use gateway_http::directory_query;

/// Provider 列表接口的聚合响应。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderListResponse {
    /// 当前可见的全部 provider 信息。
    pub all: Vec<Info>,
    /// 各能力对应的默认 provider 映射。
    pub default: HashMap<String, String>,
    /// 已完成连接校验的 provider 标识列表。
    pub connected: Vec<String>,
}

/// Provider 支持的认证方式。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ProviderAuthMethodDto {
    /// OAuth 浏览器或设备授权。
    Oauth { label: String },
    /// API 密钥认证。
    Api { label: String },
}

impl ProviderAuthMethodDto {
    /// 返回适合用户展示的认证方式名称。
    pub fn label(&self) -> &str {
        match self {
            Self::Oauth { label } | Self::Api { label } => label,
        }
    }
}

/// Provider ID 到认证方式列表的映射。
pub type ProviderAuthMethodsResponse = HashMap<String, Vec<ProviderAuthMethodDto>>;

/// OAuth 授权启动信息。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderOAuthAuthorizationDto {
    /// 用户应打开的授权 URL。
    pub url: String,
    /// 授权方式标识。
    pub method: String,
    /// 授权流程说明。
    pub instructions: String,
}

#[derive(Serialize)]
struct ProviderOAuthAuthorizeRequest {
    method: usize,
}

#[derive(Serialize)]
struct ProviderOAuthCallbackRequest<'a> {
    method: usize,
    code: &'a str,
}

#[derive(Clone, Deserialize)]
pub struct KimiNativeModel {
    pub label: String,
}

#[derive(Clone, Deserialize)]
pub struct KimiNativeQuotaWindow {
    #[serde(rename = "usedRatio")]
    pub used_ratio: f64,
}

#[derive(Clone, Deserialize)]
pub struct KimiNativeQuota {
    pub windows: std::collections::BTreeMap<String, KimiNativeQuotaWindow>,
}

#[derive(Clone)]
pub struct KimiNativeDetails {
    pub models: Vec<KimiNativeModel>,
    pub quota: KimiNativeQuota,
}

#[derive(Serialize)]
struct KimiNativeRead {
    action: &'static str,
}

impl GatewayModelProviderClient {
    /// 获取指定目录上下文下可用的 provider 列表。
    pub async fn provider_list(
        &self,
        directory: Option<&str>,
    ) -> Result<ProviderListResponse, String> {
        self.transport.get_json("/v1/provider", &directory_query(directory)).await
    }

    pub async fn refresh_provider_list(&self) -> Result<ProviderListResponse, String> {
        self.transport.get_json("/v1/provider", &[("refresh".into(), "true".into())]).await
    }

    pub async fn provider_connection_methods(
        &self,
        directory: Option<&str>,
    ) -> Result<Vec<ProviderConnectionMethod>, String> {
        self.transport
            .get_json("/v1/provider/connection-methods", &directory_query(directory))
            .await
    }

    pub async fn provider_connections(
        &self,
        directory: Option<&str>,
    ) -> Result<Vec<ProviderConnectionSummary>, String> {
        self.transport.get_json("/v1/provider/connections", &directory_query(directory)).await
    }

    pub async fn connect_provider(
        &self,
        directory: Option<&str>,
        request: &ProviderConnectRequest,
    ) -> Result<ProviderConnectResult, String> {
        self.transport
            .post_json("/v1/provider/connections", &directory_query(directory), request)
            .await
    }

    pub async fn select_provider_connection(
        &self,
        directory: Option<&str>,
        connection_id: &str,
    ) -> Result<ProviderConnectionSummary, String> {
        let id = encode_path_segment(required_value("connection ID", connection_id)?);
        self.transport
            .post_json(
                &format!("/v1/provider/connections/{id}/select"),
                &directory_query(directory),
                &(),
            )
            .await
    }

    pub async fn disconnect_provider(
        &self,
        directory: Option<&str>,
        connection_id: &str,
    ) -> Result<bool, String> {
        let id = encode_path_segment(required_value("connection ID", connection_id)?);
        self.transport
            .delete_json(
                &format!("/v1/provider/connections/{id}"),
                &directory_query(directory),
                &(),
            )
            .await
    }

    pub async fn kimi_native_details(
        &self,
        directory: Option<&str>,
        connection_id: &str,
    ) -> Result<KimiNativeDetails, String> {
        let id = encode_path_segment(required_value("connection ID", connection_id)?);
        let path = format!("/v1/provider/connections/{id}/kimi-native");
        let query = directory_query(directory);
        let models = self.transport.post_json(&path, &query, &KimiNativeRead { action: "models" }).await?;
        let quota = self.transport.post_json(&path, &query, &KimiNativeRead { action: "quota" }).await?;
        Ok(KimiNativeDetails { models, quota })
    }

    pub async fn provider_connection_flow(
        &self,
        directory: Option<&str>,
        method_id: &str,
        flow_id: &str,
    ) -> Result<ProviderConnectionFlow, String> {
        self.transport.get_json(&flow_path(method_id, flow_id)?, &directory_query(directory)).await
    }

    pub async fn cancel_provider_connection_flow(
        &self,
        directory: Option<&str>,
        method_id: &str,
        flow_id: &str,
    ) -> Result<ProviderConnectionFlow, String> {
        self.transport
            .delete_json(&flow_path(method_id, flow_id)?, &directory_query(directory), &())
            .await
    }

    pub async fn set_provider_auth<B: Serialize>(
        &self,
        directory: Option<&str>,
        provider_id: &str,
        info: &B,
    ) -> Result<bool, String> {
        let id = encode_path_segment(required_value("provider ID", provider_id)?);
        self.transport.put_json(&format!("/v1/auth/{id}"), &directory_query(directory), info).await
    }

    pub async fn remove_provider_auth(
        &self,
        directory: Option<&str>,
        provider_id: &str,
    ) -> Result<bool, String> {
        let id = encode_path_segment(required_value("provider ID", provider_id)?);
        self.transport
            .delete_json(&format!("/v1/auth/{id}"), &directory_query(directory), &())
            .await
    }

    /// 获取全部 provider 的可用认证方式。
    pub async fn provider_auth_methods(&self) -> Result<ProviderAuthMethodsResponse, String> {
        self.provider_auth_methods_for(None).await
    }

    pub async fn provider_auth_methods_for(
        &self,
        directory: Option<&str>,
    ) -> Result<ProviderAuthMethodsResponse, String> {
        self.transport.get_json("/v1/provider/auth", &directory_query(directory)).await
    }

    /// 启动指定 provider 的 OAuth 授权流程。
    pub async fn provider_oauth_authorize(
        &self,
        provider_id: &str,
        method: usize,
    ) -> Result<Option<ProviderOAuthAuthorizationDto>, String> {
        let provider_id = required_value("provider id", provider_id)?;
        self.transport
            .post_json(
                &format!("/v1/provider/{}/oauth/authorize", encode_path_segment(provider_id)),
                &[],
                &ProviderOAuthAuthorizeRequest { method },
            )
            .await
    }

    /// 完成指定 provider 的 OAuth 回调。
    pub async fn provider_oauth_callback(
        &self,
        provider_id: &str,
        method: usize,
        code: &str,
    ) -> Result<bool, String> {
        let provider_id = required_value("provider id", provider_id)?;
        let code = required_value("OAuth callback code", code)?;
        self.transport
            .post_json(
                &format!("/v1/provider/{}/oauth/callback", encode_path_segment(provider_id)),
                &[],
                &ProviderOAuthCallbackRequest { method, code },
            )
            .await
    }
}

fn flow_path(method_id: &str, flow_id: &str) -> Result<String, String> {
    let method = encode_path_segment(required_value("method ID", method_id)?);
    let flow = encode_path_segment(required_value("flow ID", flow_id)?);
    Ok(format!("/v1/provider/connections/flows/{method}/{flow}"))
}

fn required_value<'a>(name: &str, value: &'a str) -> Result<&'a str, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(format!("{name} must not be empty"));
    }
    Ok(value)
}

fn encode_path_segment(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
#[path = "provider_api_tests.rs"]
mod provider_api_tests;
