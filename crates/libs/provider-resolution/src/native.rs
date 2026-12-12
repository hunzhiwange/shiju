use crate::{State, Info, ProviderSource, from_models_dev_provider};
use provider_config_reader as config;
use provider_model_cache as models;
use provider_auth_reader as auth;
use serde_json::Value;
use std::collections::HashMap;

fn snapshot_env() -> HashMap<String, String> {
    std::env::vars_os()
        .map(|(k, v)| (k.to_string_lossy().to_string(), v.to_string_lossy().to_string()))
        .collect()
}


pub(crate) async fn load_state_impl(apply_enabled_filter: bool) -> State {
    models::init();
    let _cfg = config::get().await;
    let models_dev = models::get().await;

    let mut database = models_dev
        .into_iter()
        .map(|(k, v)| (k, from_models_dev_provider(v)))
        .collect::<HashMap<_, _>>();

    for provider in database.values_mut() {
        for model in provider.models.values_mut() {
            model.status = "disabled".to_string();
        }
    }

    let mut providers: HashMap<String, Info> = HashMap::new();
    let config_providers: Vec<(String, Value)> = config::load_provider_overrides().await;

    crate::overrides::apply_overrides(&mut database, &config_providers);

    let env_vars = snapshot_env();
    for provider in database.values_mut() {
        let key = provider
            .env
            .iter()
            .filter_map(|k| env_vars.get(k).cloned())
            .find(|v| !v.is_empty());
        if let Some(k) = key {
            provider.source = ProviderSource::Env;
            if provider.env.len() == 1 {
                provider.key = Some(k);
            }
        }
    }

    for (provider_id, auth::Info::Api(api)) in auth::all() {
        if let Some(p) = database.get_mut(&provider_id) {
            p.source = ProviderSource::Api;
            if p.key.as_deref().unwrap_or_default().trim().is_empty() {
                p.key = Some(api.key);
            }
        }
    }

    for (provider_id, provider) in database.iter_mut() {
        let configured = config_providers
            .iter()
            .find(|(configured_id, _)| configured_id == provider_id)
            .map(|(_, value)| value);
        let configured_api = configured
            .and_then(|value| value.get("api"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let configured_models = configured
            .and_then(|value| value.get("models"))
            .and_then(Value::as_object);
        let bearer = provider
            .key
            .as_deref()
            .filter(|key| provider_model_discovery::is_real_bearer(key))
            .map(str::to_string)
            .or_else(|| {
                provider
                    .env
                    .iter()
                    .filter_map(|name| env_vars.get(name))
                    .find(|key| provider_model_discovery::is_real_bearer(key))
                    .cloned()
            });
        let Some(bearer) = bearer else {
            continue;
        };

        if let Err(error) = provider_model_discovery::discover_and_merge_provider(
            provider,
            configured_api.as_deref(),
            configured_models,
            &bearer,
        )
        .await
        {
            tracing::debug!(
                provider_id,
                category = error.category(),
                "remote_model_discovery_failed"
            );
        }
    }

    for (provider_id, provider) in database.into_iter() {
        let mut provider = provider;

        if apply_enabled_filter {
            provider.models.retain(|_, m| m.status == "active");
        }

        if apply_enabled_filter && provider.models.is_empty() {
            continue;
        }

        providers.insert(provider_id.clone(), provider);
    }

    State { providers }
}

#[cfg(test)]
#[path = "native_tests.rs"]
mod tests;
