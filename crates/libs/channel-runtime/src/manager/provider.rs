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

    let provider = create_provider_nonblocking(
        provider_name,
        ctx.api_key.clone(),
        api_url.map(ToString::to_string),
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

pub async fn create_provider_nonblocking(
    provider_name: &str,
    api_key: Option<String>,
    api_url: Option<String>,
    provider_runtime_options: agent_providers::ProviderRuntimeOptions,
) -> anyhow::Result<Box<dyn Provider>> {
    let provider_name = provider_name.to_string();

    #[cfg(not(target_arch = "wasm32"))]
    let provider = tokio::task::spawn_blocking(move || {
        agent_providers::create_provider_with_url_and_options(
            &provider_name,
            api_key.as_deref(),
            api_url.as_deref(),
            &provider_runtime_options,
        )
    })
    .await
    .context("failed to join provider initialization task")??;

    #[cfg(target_arch = "wasm32")]
    let provider = agent_providers::create_provider_with_url_and_options(
        &provider_name,
        api_key.as_deref(),
        api_url.as_deref(),
        &provider_runtime_options,
    )?;

    Ok(provider)
}

#[cfg(test)]
#[path = "provider_tests.rs"]
mod provider_tests;
