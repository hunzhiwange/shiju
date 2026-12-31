use crate::{Info, ProviderSource, State};
use model_state::from_models_dev_model;
use provider_auth_reader as auth;
use provider_config_reader as config;
use provider_model_cache as models;
use serde_json::Value;
use std::collections::HashMap;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;

fn snapshot_env() -> HashMap<String, String> {
    std::env::vars_os()
        .map(|(k, v)| (k.to_string_lossy().to_string(), v.to_string_lossy().to_string()))
        .collect()
}

fn from_models_dev_provider_disabled(provider: &models::Provider) -> Info {
    let mut converted_models = HashMap::with_capacity(provider.models.len());
    for model in provider.models.values() {
        let mut converted = from_models_dev_model(provider, model);
        converted.status = "disabled".to_string();
        converted_models.insert(model.id.clone(), converted);
    }

    Info {
        id: provider.id.clone(),
        source: ProviderSource::Custom,
        name: provider.name.clone(),
        env: provider.env.clone(),
        key: None,
        options: HashMap::new(),
        models: converted_models,
    }
}

async fn join_all<F, T>(futures: impl IntoIterator<Item = F>) -> Vec<T>
where
    F: Future<Output = T>,
{
    enum Slot<F, T> {
        Pending(Pin<Box<F>>),
        Ready(Option<T>),
    }

    let mut slots: Vec<Slot<F, T>> =
        futures.into_iter().map(|future| Slot::Pending(Box::pin(future))).collect();
    poll_fn(|cx| {
        let mut all_done = true;
        for slot in &mut slots {
            if let Slot::Pending(future) = slot {
                match future.as_mut().poll(cx) {
                    Poll::Ready(output) => *slot = Slot::Ready(Some(output)),
                    Poll::Pending => all_done = false,
                }
            }
        }
        if all_done {
            let results = slots
                .iter_mut()
                .map(|slot| match slot {
                    Slot::Ready(value) => value.take().expect("completed future output"),
                    Slot::Pending(_) => unreachable!("all futures completed"),
                })
                .collect();
            Poll::Ready(results)
        } else {
            Poll::Pending
        }
    })
    .await
}

pub(crate) async fn load_state_impl(apply_enabled_filter: bool) -> State {
    models::init();
    let _cfg = config::get().await;
    let models_dev = models::providers_arc().await;

    let mut database = HashMap::with_capacity(models_dev.len());
    for (k, v) in models_dev.iter() {
        database.insert(k.clone(), from_models_dev_provider_disabled(v));
    }

    let mut providers: HashMap<String, Info> = HashMap::new();
    let config_providers: Vec<(String, Value)> = config::load_provider_overrides().await;

    crate::overrides::apply_overrides(&mut database, &config_providers);

    let env_vars = snapshot_env();
    for provider in database.values_mut() {
        let key =
            provider.env.iter().filter_map(|k| env_vars.get(k).cloned()).find(|v| !v.is_empty());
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

    let candidate_ids: Vec<String> = database.keys().cloned().collect();
    let mut discovery_targets = Vec::new();
    for provider_id in candidate_ids {
        let Some(provider) = database.get(&provider_id) else {
            continue;
        };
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
        let configured = config_providers
            .iter()
            .find(|(configured_id, _)| configured_id == &provider_id)
            .map(|(_, value)| value);
        let configured_api = configured
            .and_then(|value| value.get("api"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let configured_models =
            configured.and_then(|value| value.get("models")).and_then(Value::as_object);
        if let Some(provider) = database.remove(&provider_id) {
            discovery_targets.push((
                provider_id,
                provider,
                configured_api,
                configured_models,
                bearer,
            ));
        }
    }

    let discovered = join_all(discovery_targets.into_iter().map(
        |(provider_id, mut provider, configured_api, configured_models, bearer)| async move {
            let result = provider_model_discovery::discover_and_merge_provider(
                &mut provider,
                configured_api.as_deref(),
                configured_models,
                &bearer,
            )
            .await;
            (provider_id, provider, result)
        },
    ))
    .await;

    for (provider_id, provider, result) in discovered {
        if let Err(error) = result {
            tracing::debug!(
                provider_id,
                category = error.category(),
                "remote_model_discovery_failed"
            );
        }
        database.insert(provider_id, provider);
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
