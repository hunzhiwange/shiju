//! 模型提供商兼容转发。
use super::GatewayClient;
pub use gateway_model_provider::{
    KimiNativeDetails, ProviderAuthMethodDto, ProviderAuthMethodsResponse, ProviderConnectRequest,
    ProviderConnectResult, ProviderConnectionChallenge, ProviderConnectionFlow,
    ProviderConnectionKind, ProviderConnectionMethod, ProviderConnectionSummary,
    ProviderListResponse, ProviderOAuthAuthorizationDto,
};

impl GatewayClient {
    /// 获取指定目录上下文下可用的 provider 列表。
    pub async fn provider_list(
        &self,
        directory: Option<&str>,
    ) -> Result<ProviderListResponse, String> {
        self.model_provider().provider_list(directory).await
    }

    pub async fn provider_connection_methods(
        &self,
        directory: Option<&str>,
    ) -> Result<Vec<ProviderConnectionMethod>, String> {
        self.model_provider().provider_connection_methods(directory).await
    }

    pub async fn provider_connections(
        &self,
        directory: Option<&str>,
    ) -> Result<Vec<ProviderConnectionSummary>, String> {
        self.model_provider().provider_connections(directory).await
    }

    pub async fn connect_provider(
        &self,
        directory: Option<&str>,
        request: &ProviderConnectRequest,
    ) -> Result<ProviderConnectResult, String> {
        self.model_provider().connect_provider(directory, request).await
    }

    pub async fn select_provider_connection(
        &self,
        directory: Option<&str>,
        connection_id: &str,
    ) -> Result<ProviderConnectionSummary, String> {
        self.model_provider().select_provider_connection(directory, connection_id).await
    }

    pub async fn disconnect_provider(
        &self,
        directory: Option<&str>,
        connection_id: &str,
    ) -> Result<bool, String> {
        self.model_provider().disconnect_provider(directory, connection_id).await
    }

    pub async fn kimi_native_details(
        &self,
        directory: Option<&str>,
        connection_id: &str,
    ) -> Result<KimiNativeDetails, String> {
        self.model_provider().kimi_native_details(directory, connection_id).await
    }

    pub async fn provider_connection_flow(
        &self,
        directory: Option<&str>,
        method_id: &str,
        flow_id: &str,
    ) -> Result<ProviderConnectionFlow, String> {
        self.model_provider().provider_connection_flow(directory, method_id, flow_id).await
    }

    pub async fn cancel_provider_connection_flow(
        &self,
        directory: Option<&str>,
        method_id: &str,
        flow_id: &str,
    ) -> Result<ProviderConnectionFlow, String> {
        self.model_provider().cancel_provider_connection_flow(directory, method_id, flow_id).await
    }

    fn model_provider(&self) -> gateway_model_provider::GatewayModelProviderClient {
        gateway_model_provider::GatewayModelProviderClient::new(self.transport.clone())
    }

    /// 获取全部 provider 的可用认证方式。
    pub async fn provider_auth_methods(&self) -> Result<ProviderAuthMethodsResponse, String> {
        self.model_provider().provider_auth_methods().await
    }

    /// 启动指定 provider 的 OAuth 授权流程。
    pub async fn provider_oauth_authorize(
        &self,
        provider_id: &str,
        method: usize,
    ) -> Result<Option<ProviderOAuthAuthorizationDto>, String> {
        self.model_provider().provider_oauth_authorize(provider_id, method).await
    }

    /// 完成指定 provider 的 OAuth 回调。
    pub async fn provider_oauth_callback(
        &self,
        provider_id: &str,
        method: usize,
        code: &str,
    ) -> Result<bool, String> {
        self.model_provider().provider_oauth_callback(provider_id, method, code).await
    }
}

#[cfg(test)]
#[path = "provider_api_tests.rs"]
mod provider_api_tests;
