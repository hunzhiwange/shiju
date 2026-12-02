use super::{GatewayAppProviderClient, provider_collection_path};
use vw_api_app_provider_base::AppProviderSummary;
use vw_api_app_identity::{AppId};
impl GatewayAppProviderClient {
    /// Read transport-compatible presets from the gateway's existing models.dev cache.
    pub async fn app_provider_models_dev(
        &self,
        app: AppId,
    ) -> Result<Vec<vw_api_app_provider_edit::catalog::ModelDevProviderPreset>, String> {
        let path = format!("{}/catalog/models-dev", provider_collection_path(app));
        self.transport.get_json(&path, &[]).await
    }

    pub async fn app_provider_list(&self, app: AppId) -> Result<Vec<AppProviderSummary>, String> {
        self.transport.get_json(&provider_collection_path(app), &[]).await
    }
}

impl GatewayAppProviderClient {
    /// Native transport only; token authorizes the selected execution host independently.
    pub async fn app_provider_catalog(
        &self,
        app: AppId,
        host: &str,
        _token: &str,
    ) -> Result<
        vw_api_app_provider_edit::catalog::ProviderCatalog,
        gateway_app_read::AgentAppsReadError,
    > {
        use gateway_app_read::AgentAppsReadError as Error;
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (app, host, _token);
            Err(Error::Transport("authorized application reads require native transport".into()))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let base = format!("{}/catalog/state", provider_collection_path(app));
            let request = self.transport.dynamic_host_client()
                .get(format!("{}{}", self.transport.endpoint().base_url(), base))
                .query(&[("targetHostId", host)]);
            let request = if app == AppId::Codex {
                request.header(
                    vw_api_app_provider_edit::catalog::ISOLATED_LAUNCH_CATALOG_HEADER,
                    "true",
                )
            } else {
                request
            };
            let response = gateway_http::apply_request_context(request, self.transport.endpoint())
                .send()
                .await
                .map_err(|_| Error::Transport("application provider read failed".into()))?;
            let status = response.status();
            if !status.is_success() {
                // Configuration errors and permission denials must not expose raw payloads.
                return Err(Error::Http { status: status.as_u16(), body: serde_json::Value::Null });
            }
            response
                .json()
                .await
                .map_err(|_| Error::Decode("invalid application provider catalog".into()))
        }
    }
}
