use agent_config::runtime::Config;
use anyhow::Result;

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ModelProbeOutcome {
    Skipped,
    AuthOrAccess,
    Error,
}

#[cfg(test)]
pub(super) fn classify_model_probe_error(err_message: &str) -> ModelProbeOutcome {
    let lower = err_message.to_lowercase();

    if lower.contains("does not support live model discovery") {
        return ModelProbeOutcome::Skipped;
    }

    if [
        "401",
        "403",
        "429",
        "unauthorized",
        "forbidden",
        "api key",
        "token",
        "insufficient balance",
        "insufficient quota",
        "plan does not include",
        "rate limit",
    ]
    .iter()
    .any(|hint| lower.contains(hint))
    {
        return ModelProbeOutcome::AuthOrAccess;
    }

    ModelProbeOutcome::Error
}

pub(super) fn resolve_model_probe_targets(
    provider_override: Option<&str>,
    provider_keys: impl IntoIterator<Item = String>,
) -> Vec<String> {
    if let Some(provider) =
        provider_override.map(str::trim).filter(|value| !value.is_empty()).map(ToString::to_string)
    {
        return vec![provider];
    }

    let mut providers = provider_keys.into_iter().collect::<Vec<_>>();
    providers.sort();
    providers
}

pub(super) async fn doctor_model_targets(
    provider_override: Option<&str>,
    provider_keys: impl std::future::Future<Output = Result<Vec<String>>>,
) -> Result<Vec<String>> {
    if provider_override.map(str::trim).is_some_and(|value| !value.is_empty()) {
        return Ok(resolve_model_probe_targets(provider_override, Vec::<String>::new()));
    }

    let providers = provider_keys.await?;
    Ok(resolve_model_probe_targets(provider_override, providers))
}

pub(super) fn report_model_probe_targets(targets: Vec<String>) -> Result<()> {
    if targets.is_empty() {
        anyhow::bail!("No providers available for model probing");
    }

    println!("🩺 VibeWindow Doctor — Model Catalog Probe");
    println!("  Note: Model probing feature is currently disabled");
    println!("  Providers: {}", targets.join(", "));
    Ok(())
}

pub async fn run_models(
    _config: &Config,
    provider_override: Option<&str>,
    _use_cache: bool,
    provider_keys: impl std::future::Future<Output = Result<Vec<String>>>,
) -> Result<()> {
    let targets = doctor_model_targets(provider_override, provider_keys).await?;
    report_model_probe_targets(targets)
}
