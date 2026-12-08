//! 模型目录加载和状态配置持久化。网关端点由桌面壳注入。
use gateway_endpoint::GatewayEndpoint;
use desktop_i18n::settings_models::messages::Feedback;
use crate::models::{ModelMessage, ModelStatusChange, ModelsLoaded, summarize_models, model_status_patch, provider_model_status_reset_patch};

pub async fn load_models_for_settings(endpoint: GatewayEndpoint, refresh: bool) -> ModelsLoaded {
    load_models_for_directory(endpoint, None, refresh).await
}

pub async fn load_models_for_directory(
    endpoint: GatewayEndpoint,
    directory: Option<&str>,
    refresh: bool,
) -> ModelsLoaded {
    let client = vw_gateway_client::GatewayClient::new(endpoint).map_err(Feedback::gateway)?;
    let provider = gateway_model_provider::GatewayModelProviderClient::new(client.transport().clone());
    let response = if refresh {
        provider.refresh_provider_list_for_directory(directory).await
    } else {
        provider.provider_list(directory).await
    }.map_err(Feedback::gateway)?;
    Ok(crate::models::ModelCatalog {
        providers: summarize_models(
            response.all.into_iter().map(|provider| (provider.id.clone(), provider)).collect(),
        ),
        default_model: response.default_model,
    })
}
pub async fn save_statuses(endpoint: GatewayEndpoint, changes: Vec<ModelStatusChange>) -> ModelMessage {
    let config = desktop_config::ConfigAccess::new(endpoint, None);
    let result = config.patch_full_agent_config_async(model_status_patch(&changes)).await.map_err(Feedback::gateway);
    ModelMessage::ModelStatusesSaved(changes, result)
}
pub async fn reset_statuses(
    endpoint: GatewayEndpoint,
    directory: Option<String>,
    provider_id: String,
    changes: Vec<ModelStatusChange>,
) -> ModelMessage {
    let config = desktop_config::ConfigAccess::new(endpoint.clone(), None);
    let result = async {
        let full_config = config.load_full_agent_config_async().await.map_err(Feedback::gateway)?;
        if let Some(patch) = provider_model_status_reset_patch(&full_config, &provider_id) {
            config.patch_full_agent_config_async(patch).await.map_err(Feedback::gateway)?;
        }
        load_models_for_directory(endpoint, directory.as_deref(), false).await
    }.await;
    ModelMessage::ProviderModelsResetCompleted(changes, result)
}
