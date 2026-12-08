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
    /// Effective chat model for this tenant and directory.
    #[serde(default)]
    pub default_model: Option<String>,
    /// 已完成连接校验的 provider 标识列表。
    pub connected: Vec<String>,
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
        self.refresh_provider_list_for_directory(None).await
    }

    pub async fn refresh_provider_list_for_directory(
        &self,
        directory: Option<&str>,
    ) -> Result<ProviderListResponse, String> {
        let mut query = directory_query(directory);
        query.push(("refresh".into(), "true".into()));
        self.transport.get_json("/v1/provider", &query).await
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
