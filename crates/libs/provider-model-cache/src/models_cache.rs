use super::{
    Model, ModelsRefresh, ModelsRefreshStatus, ModelsSnapshot, Provider, SubscriptionProfile,
};
use provider_model_catalog::{
    bundled_models_arc, merge_bundled_protocols, merge_bundled_shiju, parse_models_text,
};
use provider_request_identity::installation;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

pub(super) const STALE_TIME: Duration = Duration::from_secs(60 * 60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;
const SUBSCRIPTION_RETRY_DELAY: Duration = Duration::from_secs(60);

pub(super) struct ModelsCache {
    path: PathBuf,
    custom_path: Option<PathBuf>,
    api_url: String,
    subscription: Option<SubscriptionProfile>,
    refresh_gate: Arc<tokio::sync::Mutex<()>>,
    state: Mutex<CacheState>,
}

struct CachedEntry {
    providers: Arc<HashMap<String, Provider>>,
    fetched_at: Option<SystemTime>,
    snapshot: OnceLock<Arc<ModelsSnapshot>>,
}

impl CachedEntry {
    fn new(providers: Arc<HashMap<String, Provider>>, fetched_at: Option<SystemTime>) -> Self {
        Self { providers, fetched_at, snapshot: OnceLock::new() }
    }

    fn cache_is_stale(&self) -> Option<bool> {
        let elapsed = self.fetched_at?.elapsed().ok()?;
        Some(elapsed >= STALE_TIME)
    }

    fn snapshot(&self) -> Arc<ModelsSnapshot> {
        Arc::clone(self.snapshot.get_or_init(|| {
            Arc::new(ModelsSnapshot {
                providers: self.providers.as_ref().clone(),
                fetched_at: self.fetched_at,
            })
        }))
    }
}

#[derive(Default)]
struct CacheState {
    entry: Option<Arc<CachedEntry>>,
    snapshot_revision: u64,
    completed_refreshes: u64,
    last_refresh: Option<(Instant, ModelsRefresh)>,
}

impl ModelsCache {
    pub(super) fn new(path: PathBuf, custom_path: Option<PathBuf>, api_url: String) -> Self {
        Self {
            path,
            custom_path,
            api_url,
            subscription: None,
            refresh_gate: Arc::default(),
            state: Mutex::default(),
        }
    }

    pub(super) fn subscription(
        cache_dir: &Path,
        source: &str,
        profile: SubscriptionProfile,
    ) -> Self {
        let api_url = format!(
            "{}/experimental/v2.0/providers/{}.json",
            source.trim_end_matches('/'),
            profile.provider_id()
        );
        let mut source_hash = DefaultHasher::new();
        api_url.hash(&mut source_hash);
        let path = cache_dir.join(format!(
            "models-v2-{}-{:016x}.json",
            profile.provider_id(),
            source_hash.finish()
        ));
        Self { subscription: Some(profile), ..Self::new(path, None, api_url) }
    }

    pub(super) async fn subscription_snapshot(
        self: &Arc<Self>,
        refresh: bool,
        disabled: bool,
    ) -> Arc<ModelsSnapshot> {
        let current = self.load_entry().await;
        if !disabled && (refresh || current.cache_is_stale() != Some(false)) {
            let recently_failed = self.state.lock().unwrap().last_refresh.as_ref().is_some_and(
                |(attempted_at, result)| {
                    result.status == ModelsRefreshStatus::Failed
                        && attempted_at.elapsed() < SUBSCRIPTION_RETRY_DELAY
                },
            );
            if refresh || !recently_failed {
                self.refresh(false).await;
                return self.snapshot().await;
            }
        }
        materialize_snapshot(current).await
    }

    #[cfg(test)]
    pub(super) fn install_for_subscription_test(
        &self,
        body: &[u8],
    ) -> Result<ModelsSnapshot, String> {
        let entry = install_entry(&self.path, body, self.subscription)?;
        Ok(ModelsSnapshot {
            providers: entry.providers.as_ref().clone(),
            fetched_at: entry.fetched_at,
        })
    }

    pub(super) fn invalidate(&self) {
        let mut state = self.state.lock().unwrap();
        state.entry = None;
        state.snapshot_revision += 1;
    }

    async fn load_entry(self: &Arc<Self>) -> Arc<CachedEntry> {
        loop {
            let revision = {
                let state = self.state.lock().unwrap();
                if let Some(entry) = &state.entry {
                    return Arc::clone(entry);
                }
                state.snapshot_revision
            };
            let cache = Arc::clone(self);
            let entry = tokio::task::spawn_blocking(move || {
                let path = cache.custom_path.as_ref().unwrap_or(&cache.path);
                read_entry(path, cache.custom_path.is_some(), cache.subscription).unwrap_or_else(
                    || {
                        let providers = if cache.subscription.is_none() {
                            bundled_models_arc()
                        } else {
                            Arc::new(HashMap::new())
                        };
                        CachedEntry::new(providers, None)
                    },
                )
            })
            .await
            .expect("model snapshot reader panicked");

            let mut state = self.state.lock().unwrap();
            if state.snapshot_revision == revision {
                return Arc::clone(state.entry.get_or_insert_with(|| Arc::new(entry)));
            }
        }
    }

    pub(super) async fn providers_arc(self: &Arc<Self>) -> Arc<HashMap<String, Provider>> {
        Arc::clone(&self.load_entry().await.providers)
    }

    pub(super) async fn get_provider(self: &Arc<Self>, id: &str) -> Option<Provider> {
        self.load_entry().await.providers.get(id).cloned()
    }

    pub(super) async fn snapshot(self: &Arc<Self>) -> Arc<ModelsSnapshot> {
        materialize_snapshot(self.load_entry().await).await
    }

    pub(super) async fn refresh(self: &Arc<Self>, disabled: bool) -> ModelsRefresh {
        if disabled {
            return ModelsRefresh {
                status: ModelsRefreshStatus::Disabled,
                fetched_at: self.remote_fetched_at().await,
                last_error: None,
            };
        }

        let observed_refreshes = self.state.lock().unwrap().completed_refreshes;
        let gate = Arc::clone(&self.refresh_gate).lock_owned().await;
        {
            let state = self.state.lock().unwrap();
            if let Some((attempted_at, result)) = &state.last_refresh {
                if observed_refreshes != state.completed_refreshes {
                    return result.clone();
                }
                if result.status == ModelsRefreshStatus::Updated
                    && attempted_at.elapsed() < STALE_TIME
                {
                    return ModelsRefresh { status: ModelsRefreshStatus::Fresh, ..result.clone() };
                }
            }
        }

        let body = match download(&self.api_url).await {
            Ok(body) => body,
            Err(error) => {
                let result = failed(self.remote_fetched_at().await, error);
                self.record_refresh(&result, None);
                return result;
            }
        };

        let cache = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            let _gate = gate;
            let (result, entry) = match install_entry(&cache.path, &body, cache.subscription) {
                Ok(entry) => (
                    ModelsRefresh {
                        status: ModelsRefreshStatus::Updated,
                        fetched_at: entry.fetched_at,
                        last_error: None,
                    },
                    Some(entry),
                ),
                Err(error) => {
                    let fetched_at = read_entry(&cache.path, false, cache.subscription)
                        .and_then(|value| value.fetched_at);
                    (failed(fetched_at, error), None)
                }
            };
            cache.record_refresh(&result, entry);
            result
        })
        .await
        .expect("model snapshot writer panicked")
    }

    async fn remote_fetched_at(&self) -> Option<SystemTime> {
        let path = self.path.clone();
        let subscription = self.subscription;
        tokio::task::spawn_blocking(move || read_entry(&path, false, subscription)?.fetched_at)
            .await
            .expect("model snapshot reader panicked")
    }

    fn record_refresh(&self, result: &ModelsRefresh, entry: Option<CachedEntry>) {
        let mut state = self.state.lock().unwrap();
        if let Some(entry) = entry {
            state.snapshot_revision += 1;
            state.entry = self.custom_path.is_none().then(|| Arc::new(entry));
        }
        state.completed_refreshes += 1;
        state.last_refresh = Some((Instant::now(), result.clone()));
    }
}

async fn materialize_snapshot(entry: Arc<CachedEntry>) -> Arc<ModelsSnapshot> {
    if let Some(snapshot) = entry.snapshot.get() {
        return Arc::clone(snapshot);
    }
    tokio::task::spawn_blocking(move || entry.snapshot())
        .await
        .expect("model snapshot builder panicked")
}

fn failed(fetched_at: Option<SystemTime>, error: String) -> ModelsRefresh {
    tracing::warn!(%error, "models.dev refresh failed");
    ModelsRefresh { status: ModelsRefreshStatus::Failed, fetched_at, last_error: Some(error) }
}

fn read_entry(
    path: &Path,
    custom: bool,
    subscription: Option<SubscriptionProfile>,
) -> Option<CachedEntry> {
    let mut file = File::open(path).ok()?;
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    let providers = parse_catalog("load_cache", &text, subscription)?;
    if providers.is_empty() || (!custom && !usable_catalog(&providers)) {
        return None;
    }
    let fetched_at =
        if custom { None } else { file.metadata().and_then(|metadata| metadata.modified()).ok() };
    Some(CachedEntry::new(
        Arc::new(merged_catalog(providers, "load_cache", subscription)),
        fetched_at,
    ))
}

fn usable_catalog(providers: &HashMap<String, Provider>) -> bool {
    providers.values().any(|provider| !provider.models.is_empty())
        && providers.iter().all(|(key, provider)| {
            !key.trim().is_empty()
                && !provider.id.trim().is_empty()
                && provider
                    .models
                    .iter()
                    .all(|(key, model)| !key.trim().is_empty() && !model.id.trim().is_empty())
        })
}

fn install_entry(
    path: &Path,
    body: &[u8],
    subscription: Option<SubscriptionProfile>,
) -> Result<CachedEntry, String> {
    let text = std::str::from_utf8(body).map_err(|_| "models.dev response is not UTF-8")?;
    let providers = parse_catalog("refresh_cache", text, subscription)
        .filter(usable_catalog)
        .ok_or("models.dev response does not contain a usable model catalog")?;
    let fetched_at = replace_snapshot(path, body).map_err(|error| {
        let cache_name = if subscription.is_some() { "subscription cache" } else { "models.json" };
        format!("Could not replace {cache_name} ({})", error.kind())
    })?;
    Ok(CachedEntry::new(
        Arc::new(merged_catalog(providers, "refresh_cache", subscription)),
        Some(fetched_at),
    ))
}

fn merged_catalog(
    mut providers: HashMap<String, Provider>,
    label: &str,
    subscription: Option<SubscriptionProfile>,
) -> HashMap<String, Provider> {
    if subscription.is_none() {
        merge_bundled_shiju(&mut providers, label);
        merge_bundled_protocols(&mut providers);
    }
    providers
}

fn parse_catalog(
    label: &str,
    text: &str,
    subscription: Option<SubscriptionProfile>,
) -> Option<HashMap<String, Provider>> {
    let Some(profile) = subscription else {
        return parse_models_text(label, text);
    };
    let id = profile.provider_id();
    let document: Value = serde_json::from_str(text).ok()?;
    if document["id"].as_str()? != id {
        return None;
    }
    let models = document["models"]
        .as_object()?
        .iter()
        .filter(|(_, model)| model["type"] == "chat")
        .map(|(key, model)| Some((key.clone(), subscription_model(key, model)?)))
        .collect::<Option<HashMap<_, _>>>()?;
    let provider = serde_json::from_value(json!({
        "id": id,
        "name": document["name"].as_str().unwrap_or(id),
        "models": models,
    }))
    .ok()?;
    Some(HashMap::from([(id.to_owned(), provider)]))
}

fn subscription_model(id: &str, model: &Value) -> Option<Model> {
    if model["id"].as_str()? != id {
        return None;
    }
    let capabilities = &model["capabilities"];
    let reasoning = &capabilities["reasoning"];
    let mut reasoning_options = Vec::new();
    if let Some(values) = reasoning["effort"].as_array() {
        reasoning_options.push(json!({ "type": "effort", "values": values }));
    }
    if reasoning["toggle"] == true {
        reasoning_options.push(json!({ "type": "toggle" }));
    }
    if let Some(budget) = reasoning["budget"].as_object() {
        reasoning_options.push(json!({
            "type": "budget_tokens", "min": budget.get("min"), "max": budget.get("max"),
        }));
    }
    let modalities = |side: &str| {
        model["modalities"][side].as_array().map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(|mime| match mime {
                    "application/pdf" => "pdf",
                    _ => mime.split('/').next().unwrap_or(mime),
                })
                .collect::<Vec<_>>()
        })
    };
    let input = modalities("input");
    let output = modalities("output");
    let attachments = input.as_ref().is_some_and(|items| items.iter().any(|item| *item != "text"));
    let mut variants = HashMap::new();
    if let Some(modes) = model["experimental"]["modes"].as_object() {
        for (name, mode) in modes {
            let tier = &mode["service_tier"];
            if tier.is_string()
                && let Some(tiers) = capabilities["service_tier"].as_array()
                && tiers.contains(tier)
            {
                variants.insert(name, json!({ "service_tier": tier }));
            }
        }
    }
    let cost = &model["cost"]["text"];
    serde_json::from_value(json!({
        "id": id,
        "name": model["name"].as_str().unwrap_or(id),
        "canonical_model_id": model["canonical_id"],
        "family": model["family"],
        "release_date": model["release_date"].as_str().unwrap_or_default(),
        "status": model["status"],
        "reasoning": reasoning["supported"].as_bool(),
        "reasoning_options": reasoning_options,
        "tool_call": capabilities["tools"]["supported"].as_bool(),
        "temperature": capabilities["temperature"].as_bool().unwrap_or(false),
        "attachment": attachments,
        "modalities": input.zip(output).map(|(input, output)| json!({ "input": input, "output": output })),
        "limit": model.get("limit").cloned().unwrap_or_else(|| json!({})),
        "cost": {
            "input": cost["input"]["price"], "output": cost["output"]["price"],
            "cache_read": cost["input"]["cache"]["read"], "cache_write": cost["input"]["cache"]["write"],
        },
        "variants": variants,
    })).ok()
}

fn replace_snapshot(path: &Path, body: &[u8]) -> io::Result<SystemTime> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged.write_all(body)?;
    staged.as_file().sync_all()?;
    let fetched_at = staged.as_file().metadata()?.modified()?;
    staged.persist(path)?;
    Ok(fetched_at)
}

async fn download(api_url: &str) -> Result<Vec<u8>, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .referer(false)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let destination = attempt.url();
            if attempt.previous().len() >= 10
                || attempt
                    .previous()
                    .first()
                    .is_none_or(|initial| initial.origin() != destination.origin())
                || !destination.username().is_empty()
                || destination.password().is_some()
            {
                return attempt.stop();
            }
            attempt.follow()
        }))
        .build()
        .map_err(|_| "Could not initialize models.dev HTTP client")?;
    let mut response = client
        .get(api_url)
        .header(reqwest::header::USER_AGENT, installation::user_agent())
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
        .map_err(download_error)?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("models.dev returned HTTP {status}"));
    }

    let too_large = || format!("models.dev response exceeds {MAX_RESPONSE_BYTES} bytes");
    if response.content_length().is_some_and(|len| len > MAX_RESPONSE_BYTES as u64) {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(download_error)? {
        if chunk.len() > MAX_RESPONSE_BYTES - bytes.len() {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn download_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "models.dev request timed out".into()
    } else {
        "Could not download models.dev response".into()
    }
}
