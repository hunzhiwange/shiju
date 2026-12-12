use super::*;

pub use channel_support::prompt::filtered_tool_specs_for_runtime;

pub async fn get_or_create_provider(
    ctx: &ChannelRuntimeContext,
    provider_name: &str,
) -> anyhow::Result<Arc<dyn Provider>> {
    if let Some(existing) =
        ctx.provider_cache.lock().unwrap_or_else(|e| e.into_inner()).get(provider_name).cloned()
    {
        return Ok(existing);
    }

    if provider_name == ctx.default_provider.as_str() {
        return Ok(Arc::clone(&ctx.provider));
    }

    let defaults = runtime_defaults_snapshot(ctx);
    let api_url = if provider_name == defaults.default_provider.as_str() {
        defaults.api_url.as_deref()
    } else {
        None
    };

    let provider = create_resilient_provider_nonblocking(
        provider_name,
        ctx.api_key.clone(),
        api_url.map(ToString::to_string),
        ctx.reliability.as_ref().clone(),
        ctx.provider_runtime_options.clone(),
    )
    .await?;
    let provider: Arc<dyn Provider> = Arc::from(provider);

    if let Err(err) = provider.warmup().await {
        tracing::warn!(provider = provider_name, "Provider warmup failed: {err}");
    }

    let mut cache = ctx.provider_cache.lock().unwrap_or_else(|e| e.into_inner());
    let cached = cache.entry(provider_name.to_string()).or_insert_with(|| Arc::clone(&provider));
    Ok(Arc::clone(cached))
}

pub async fn create_resilient_provider_nonblocking(
    provider_name: &str,
    api_key: Option<String>,
    api_url: Option<String>,
    reliability: agent_config::runtime_schema::ReliabilityConfig,
    provider_runtime_options: agent_providers::ProviderRuntimeOptions,
) -> anyhow::Result<Box<dyn Provider>> {
    let provider_name = provider_name.to_string();

    #[cfg(not(target_arch = "wasm32"))]
    let provider = tokio::task::spawn_blocking(move || {
        agent_providers::create_resilient_provider_with_options(
            &provider_name,
            api_key.as_deref(),
            api_url.as_deref(),
            &reliability,
            &provider_runtime_options,
        )
    })
    .await
    .context("failed to join provider initialization task")??;

    #[cfg(target_arch = "wasm32")]
    let provider = agent_providers::create_resilient_provider_with_options(
        &provider_name,
        api_key.as_deref(),
        api_url.as_deref(),
        &reliability,
        &provider_runtime_options,
    )?;

    Ok(provider)
}

pub async fn create_routed_provider_nonblocking(
    provider_name: &str,
    api_key: Option<String>,
    api_url: Option<String>,
    reliability: agent_config::runtime_schema::ReliabilityConfig,
    model_routes: Vec<agent_config::runtime_schema::ModelRouteConfig>,
    default_model: String,
    provider_runtime_options: agent_providers::ProviderRuntimeOptions,
) -> anyhow::Result<Box<dyn Provider>> {
    let provider_name = provider_name.to_string();

    #[cfg(not(target_arch = "wasm32"))]
    let provider = tokio::task::spawn_blocking(move || {
        agent_providers::create_routed_provider_with_options(
            &provider_name,
            api_key.as_deref(),
            api_url.as_deref(),
            &reliability,
            &model_routes,
            &default_model,
            &provider_runtime_options,
        )
    })
    .await
    .context("failed to join routed provider initialization task")??;

    #[cfg(target_arch = "wasm32")]
    let provider = agent_providers::create_routed_provider_with_options(
        &provider_name,
        api_key.as_deref(),
        api_url.as_deref(),
        &reliability,
        &model_routes,
        &default_model,
        &provider_runtime_options,
    )?;

    Ok(provider)
}

#[cfg(test)]
#[path = "provider_tests.rs"]
mod provider_tests;
