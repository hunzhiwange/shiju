use crate::provider_catalog::{build_catalog_from_sources, load_popular_providers_from_config};
use crate::provider_message::ProvidersLoaded;
use crate::provider_models::*;
use crate::provider_state::CustomProviderDraft;
use desktop_config::ConfigAccess;
use desktop_i18n::settings_models::messages::Feedback;
use gateway_endpoint::GatewayEndpoint;
use model_types::{
    Info, ProviderConnectRequest, ProviderConnectResult, ProviderConnectionKind,
    ProviderConnectionMethod, ProviderConnectionSummary,
};
use std::collections::{HashMap, HashSet};
use vw_gateway_client::GatewayClient;

pub async fn load_gateway_providers(
    endpoint: GatewayEndpoint,
    directory: Option<&str>,
) -> Result<HashMap<String, Info>, String> {
    let response = GatewayClient::new(endpoint)?.provider_list(directory).await?;
    Ok(response.all.into_iter().map(|provider| (provider.id.clone(), provider)).collect())
}

pub(crate) async fn load_settings(
    endpoint: GatewayEndpoint,
    config: ConfigAccess,
    directory: Option<&str>,
) -> ProvidersLoaded {
    let client = GatewayClient::new(endpoint).map_err(Feedback::gateway)?;
    let connections = client.provider_connections(directory).await.map_err(Feedback::gateway)?;
    let providers = client
        .provider_list(directory)
        .await
        .map_err(Feedback::gateway)?
        .all
        .into_iter()
        .map(|provider| (provider.id.clone(), provider))
        .collect();
    let cfg = config.load_full_agent_config_async().await.map_err(Feedback::gateway)?;
    let (patterns, configured) = load_popular_providers_from_config(&cfg);
    let raw_providers = provider_model_cache::get().await;
    let catalog = build_catalog_from_sources(&raw_providers, &providers);
    Ok((providers, patterns, configured, catalog, connections))
}

pub(crate) async fn load_connection_methods(
    client: GatewayClient,
    provider_id: String,
    directory: Option<&str>,
) -> Result<Vec<ProviderConnectionMethod>, Feedback> {
    Ok(client
        .provider_connection_methods(directory)
        .await
        .map_err(connection_error)?
        .into_iter()
        .filter(|method| method.provider_id == provider_id)
        .collect())
}

pub(crate) async fn connect_provider(
    client: GatewayClient,
    request: ProviderConnectRequest,
    directory: Option<&str>,
) -> Result<ProviderConnectResult, Feedback> {
    client.connect_provider(directory, &request).await.map_err(connection_error)
}

pub(crate) fn connection_error(error: String) -> Feedback {
    let key = if error.starts_with("gateway request failed: ") {
        "网关拒绝了连接操作"
    } else {
        "无法完成网关连接操作，请重试"
    };
    Feedback::owned(key, vec![])
}

pub async fn load_custom_provider_draft(
    endpoint: GatewayEndpoint,
    config: ConfigAccess,
    provider_id: String,
    directory: Option<String>,
) -> Result<CustomProviderDraft, Feedback> {
    let cfg = config.load_full_agent_config_async().await.map_err(Feedback::gateway)?;
    let raw = cfg.providers.get(&provider_id);
    let settings_providers =
        load_gateway_providers(endpoint, directory.as_deref()).await.map_err(Feedback::gateway)?;
    let settings = settings_providers.get(&provider_id);
    let catalog = provider_model_cache::get().await;
    let catalog_provider = catalog.get(&provider_id);
    let catalog_model_ids = catalog_provider
        .map(|provider| provider.models.keys().cloned().collect::<HashSet<_>>())
        .unwrap_or_default();

    let mut draft = match (raw, settings) {
        (Some(raw), Some(settings)) => {
            merge_custom_provider_draft(&provider_id, raw, settings, &catalog_model_ids)?
        }
        (Some(raw), None) => {
            let mut draft = custom_provider_draft_from_value(&provider_id, raw)?;
            for model in &mut draft.models {
                model.from_catalog = catalog_model_ids.contains(&model.model_id);
            }
            draft
        }
        (None, Some(settings)) => {
            draft_from_settings_provider(&provider_id, settings, &catalog_model_ids)
        }
        (None, None) => {
            return Err(Feedback::owned(
                "提供商 %s 不在系统配置的 providers 中",
                vec![provider_id],
            ));
        }
    };
    if let Some(catalog_provider) = catalog_provider {
        for model in &mut draft.models {
            if let Some(catalog_model) = catalog_provider.models.get(model.model_id.trim()) {
                model.default_limits = Some(catalog_model_limit_defaults(catalog_model));
            }
        }
    }
    Ok(draft)
}

pub async fn save_custom_provider(
    endpoint: GatewayEndpoint,
    config: ConfigAccess,
    draft: CustomProviderDraft,
    directory: Option<String>,
) -> ProvidersLoaded {
    let directory = directory.as_deref();
    let provider_id = draft.provider_id.trim().to_string();
    let cfg = config.load_full_agent_config_async().await.map_err(Feedback::gateway)?;
    let existing_provider = cfg.providers.get(&provider_id);
    let (_, patch) = custom_provider_patch_from_draft(&draft, existing_provider)?;
    let key = draft.api_key.trim();
    let client = GatewayClient::new(endpoint.clone()).map_err(Feedback::gateway)?;
    let use_key =
        !crate::provider_state::is_shiju_official_provider_id(&provider_id) && !key.is_empty();

    config.patch_full_agent_config_async(patch).await.map_err(Feedback::gateway)?;
    if use_key {
        let methods =
            load_connection_methods(client.clone(), provider_id.clone(), directory).await?;
        let method = methods
            .iter()
            .find(|method| {
                method.kind == ProviderConnectionKind::ApiKey && method.method_id == "api-key"
            })
            .ok_or_else(|| Feedback::owned("网关未提供 API 密钥连接方式", vec![]))?;
        let result = connect_provider(
            client.clone(),
            ProviderConnectRequest {
                provider_id,
                method_id: method.method_id.clone(),
                input: serde_json::json!({"key": key}),
            },
            directory,
        )
        .await?;
        let ProviderConnectResult::Connected { connection } = result else {
            return Err(Feedback::owned("网关返回了无效的连接状态", vec![]));
        };
        select_first_connection(&client, &connection, directory).await?;
    }
    load_settings(endpoint, config, directory).await
}

pub(crate) async fn select_first_connection(
    client: &GatewayClient,
    connection: &ProviderConnectionSummary,
    directory: Option<&str>,
) -> Result<(), Feedback> {
    if connection.inference_available != Some(false)
        && !connection.selected
        && !client
            .provider_connections(directory)
            .await
            .map_err(connection_error)?
            .iter()
            .any(|other| other.provider_id == connection.provider_id && other.selected)
    {
        client
            .select_provider_connection(directory, &connection.connection_id)
            .await
            .map_err(connection_error)?;
    }
    Ok(())
}
