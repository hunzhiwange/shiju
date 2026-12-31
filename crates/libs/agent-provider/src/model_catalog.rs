use super::provider::{
    ApiInfo, CapabilityIO, Model, ModelCost, ModelCostCache, ModelLimit, ProviderSource, State,
    default_model_capabilities,
};
use model_reasoning::ReasoningOption;
use model_state::{DEFAULT_MODEL_CONTEXT_LIMIT, DEFAULT_MODEL_OUTPUT_LIMIT};
use model_types::{CatalogExecutionCapabilities, ModelConnectionRef};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static CONNECTION_CATALOG_REVISION: AtomicU64 = AtomicU64::new(1);

pub(crate) fn connection_catalog_revision() -> u64 {
    CONNECTION_CATALOG_REVISION.load(Ordering::Acquire)
}

fn bump_connection_catalog_revision() {
    CONNECTION_CATALOG_REVISION.fetch_add(1, Ordering::AcqRel);
}
use vw_api_model_catalog::{ModelCapabilityState, ModelCatalogEntry, ModelCatalogReadResponse};
use vw_api_transport::TenantScope;

pub use provider_model_cache::SubscriptionProfile;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ConnectionCatalogKey {
    pub scope: TenantScope,
    pub host: String,
    pub directory: String,
    pub provider_id: String,
    pub connection_id: String,
    pub method_id: String,
    pub binding_revision: String,
    pub endpoint_revision: Option<(String, String)>,
}

#[derive(Default, PartialEq, Eq)]
pub struct AuthorizedModels {
    pub model_ids: BTreeSet<String>,
    pub endpoint: Option<ApiInfo>,
    pub overrides: BTreeMap<String, ConnectionModel>,
}

impl AuthorizedModels {
    pub fn with_endpoint(model_ids: BTreeSet<String>, endpoint: ApiInfo) -> Self {
        Self { model_ids, endpoint: Some(endpoint), ..Self::default() }
    }
}

#[derive(PartialEq, Eq)]
pub struct ConnectionModel {
    pub endpoint: Option<ApiInfo>,
    pub tools: bool,
    pub vision: bool,
    pub reasoning: bool,
    pub reasoning_options: Option<Vec<ReasoningOption>>,
    pub context_limit: Option<u64>,
    pub input_limit: Option<u64>,
    pub output_limit: Option<u64>,
}

#[derive(Clone, Default)]
pub struct ConnectionCatalogSnapshot {
    pub revision: u64,
    pub models: Option<Arc<AuthorizedModels>>,
    discovery_status: Option<u16>,
    checked_at: Option<Instant>,
    public_models: Option<Arc<provider_model_cache::Provider>>,
    previously_authorized: bool,
}

impl ConnectionCatalogSnapshot {
    pub fn static_models(models: AuthorizedModels) -> Self {
        Self { revision: 0, models: Some(Arc::new(models)), ..Self::default() }
    }

    pub fn is_pending(&self) -> bool {
        self.checked_at.is_none()
    }

    pub(crate) fn checked_at(&self) -> Option<Instant> {
        self.checked_at
    }

    pub fn is_fresh(&self, success_ttl: Duration, failure_ttl: Duration) -> bool {
        self.is_fresh_at(Instant::now(), success_ttl, failure_ttl)
    }

    fn is_fresh_at(&self, now: Instant, success_ttl: Duration, failure_ttl: Duration) -> bool {
        self.checked_at.is_some_and(|checked_at| {
            now.saturating_duration_since(checked_at)
                < if self.models.is_some() { success_ttl } else { failure_ttl }
        })
    }
}

pub enum ConnectionCatalog {
    Unavailable,
    Selected {
        key: ConnectionCatalogKey,
        snapshot: ConnectionCatalogSnapshot,
        #[cfg(not(target_arch = "wasm32"))]
        public_metadata: Option<Arc<provider_model_cache::ModelsSnapshot>>,
        profile: Option<SubscriptionProfile>,
    },
}

pub type ConnectionCatalogs = BTreeMap<String, ConnectionCatalog>;

#[cfg(test)]
#[path = "model_catalog_renewal_tests.rs"]
mod renewal_tests;
pub(crate) type ConnectionCatalogVersions = BTreeMap<String, Option<ConnectionCatalogVersion>>;

#[derive(PartialEq, Eq)]
pub(crate) struct ConnectionCatalogVersion {
    pub(crate) key: ConnectionCatalogKey,
    pub(crate) needs_account_discovery: bool,
    pub(crate) discovery_status: Option<u16>,
    revision: u64,
    models: Option<Arc<AuthorizedModels>>,
    profile: Option<SubscriptionProfile>,
    #[cfg(not(target_arch = "wasm32"))]
    fetched_at: Option<std::time::SystemTime>,
}

#[derive(Default)]
pub struct ConnectionCatalogCache {
    state: Mutex<ConnectionCacheState>,
    completed: tokio::sync::watch::Sender<()>,
}

#[derive(Default)]
struct ConnectionCacheState {
    revision: u64,
    entries: HashMap<ConnectionCatalogKey, ConnectionCatalogSnapshot>,
}

pub struct ConnectionDiscovery<'a> {
    cache: &'a ConnectionCatalogCache,
    key: ConnectionCatalogKey,
    revision: u64,
}

impl ConnectionDiscovery<'_> {
    pub fn finish(self, models: Option<AuthorizedModels>) -> bool {
        self.cache.finish(&self, models, None, None)
    }

    pub fn finish_failed(self, status: u16) -> bool {
        self.cache.finish(&self, None, None, Some(status))
    }

    pub fn finish_with_public_models(
        self,
        models: AuthorizedModels,
        metadata: provider_model_cache::Provider,
    ) -> bool {
        self.cache.finish(&self, Some(models), Some(Arc::new(metadata)), None)
    }
}

impl Drop for ConnectionDiscovery<'_> {
    fn drop(&mut self) {
        self.cache.finish(self, None, None, None);
    }
}

impl ConnectionCatalogCache {
    #[cfg(feature = "test-support")]
    pub fn age_grant_for_test(&self, key: &ConnectionCatalogKey, age: Duration) {
        let mut state = self.state.lock().unwrap();
        let entry = state.entries.get_mut(key).expect("discovered grant");
        assert!(entry.models.is_some());
        entry.checked_at = Some(Instant::now() - age);
        bump_connection_catalog_revision();
    }

    pub fn read(&self, key: &ConnectionCatalogKey) -> Option<ConnectionCatalogSnapshot> {
        self.state.lock().unwrap().entries.get(key).cloned()
    }

    pub async fn read_after_discovery(
        &self,
        key: &ConnectionCatalogKey,
    ) -> Option<ConnectionCatalogSnapshot> {
        let mut completed = self.completed.subscribe();
        loop {
            let snapshot = self.read(key);
            if !snapshot.as_ref().is_some_and(ConnectionCatalogSnapshot::is_pending) {
                return snapshot;
            }
            completed.changed().await.ok()?;
        }
    }

    pub fn begin(&self, key: ConnectionCatalogKey) -> Option<ConnectionDiscovery<'_>> {
        let mut state = self.state.lock().unwrap();
        if state.entries.get(&key).is_some_and(|entry| entry.checked_at.is_none()) {
            return None;
        }
        Some(self.begin_locked(&mut state, key))
    }

    pub fn begin_if_stale(
        &self,
        key: ConnectionCatalogKey,
        success_ttl: Duration,
        failure_ttl: Duration,
    ) -> Option<ConnectionDiscovery<'_>> {
        let mut state = self.state.lock().unwrap();
        if state
            .entries
            .get(&key)
            .is_some_and(|entry| entry.is_pending() || entry.is_fresh(success_ttl, failure_ttl))
        {
            return None;
        }
        Some(self.begin_locked(&mut state, key))
    }

    pub fn begin_renewal(
        &self,
        key: ConnectionCatalogKey,
        success_ttl: Duration,
        failure_ttl: Duration,
    ) -> Option<ConnectionDiscovery<'_>> {
        self.begin_renewal_at(key, Instant::now(), success_ttl, failure_ttl)
    }

    fn begin_renewal_at(
        &self,
        key: ConnectionCatalogKey,
        now: Instant,
        success_ttl: Duration,
        failure_ttl: Duration,
    ) -> Option<ConnectionDiscovery<'_>> {
        let mut state = self.state.lock().unwrap();
        let entry = state.entries.get(&key)?;
        if !entry.previously_authorized
            || entry.is_pending()
            || entry.is_fresh_at(now, success_ttl, failure_ttl)
        {
            return None;
        }
        Some(self.begin_locked(&mut state, key))
    }

    fn begin_locked(
        &self,
        state: &mut ConnectionCacheState,
        key: ConnectionCatalogKey,
    ) -> ConnectionDiscovery<'_> {
        let previously_authorized =
            state.entries.get(&key).is_some_and(|entry| entry.previously_authorized);
        state.revision += 1;
        let revision = state.revision;
        state.entries.insert(
            key.clone(),
            ConnectionCatalogSnapshot {
                revision,
                previously_authorized,
                ..ConnectionCatalogSnapshot::default()
            },
        );
        bump_connection_catalog_revision();
        ConnectionDiscovery { cache: self, key, revision }
    }

    fn finish(
        &self,
        discovery: &ConnectionDiscovery<'_>,
        models: Option<AuthorizedModels>,
        public_models: Option<Arc<provider_model_cache::Provider>>,
        discovery_status: Option<u16>,
    ) -> bool {
        let mut state = self.state.lock().unwrap();
        let Some(entry) =
            state.entries.get(&discovery.key).filter(|entry| entry.revision == discovery.revision)
        else {
            return false;
        };
        let previously_authorized = entry.previously_authorized || models.is_some();
        state.revision += 1;
        let revision = state.revision;
        state.entries.insert(
            discovery.key.clone(),
            ConnectionCatalogSnapshot {
                revision,
                models: models.map(Arc::new),
                discovery_status,
                checked_at: Some(Instant::now()),
                public_models,
                previously_authorized,
            },
        );
        bump_connection_catalog_revision();
        self.completed.send_replace(());
        true
    }

    pub fn invalidate(&self, key: &ConnectionCatalogKey) {
        let mut state = self.state.lock().unwrap();
        let previous = state.entries.len();
        state.entries.retain(|candidate, _| {
            !(candidate.scope == key.scope
                && candidate.host == key.host
                && candidate.directory == key.directory
                && candidate.provider_id == key.provider_id
                && candidate.connection_id == key.connection_id
                && candidate.method_id == key.method_id
                && candidate.binding_revision == key.binding_revision
                && (key.endpoint_revision.is_none()
                    || candidate.endpoint_revision == key.endpoint_revision))
        });
        if state.entries.len() != previous {
            bump_connection_catalog_revision();
            self.completed.send_replace(());
        }
    }
}

impl ConnectionCatalog {
    pub(crate) fn version(&self) -> Option<ConnectionCatalogVersion> {
        let Self::Selected { key, snapshot, profile, .. } = self else {
            return None;
        };
        Some(ConnectionCatalogVersion {
            key: key.clone(),
            needs_account_discovery: profile.is_some()
                && snapshot.models.is_none()
                && snapshot.is_pending(),
            discovery_status: snapshot.discovery_status,
            revision: snapshot.revision,
            models: snapshot.models.clone(),
            profile: *profile,
            #[cfg(not(target_arch = "wasm32"))]
            fetched_at: match self {
                Self::Selected { public_metadata: Some(metadata), .. } => metadata.fetched_at,
                _ => None,
            },
        })
    }

    pub(crate) fn grants(&self) -> Option<&AuthorizedModels> {
        match self {
            Self::Selected { snapshot, .. } => snapshot.models.as_deref(),
            Self::Unavailable => None,
        }
    }
}

pub(crate) fn connection_enriched_providers(
    models_dev: &HashMap<String, provider_model_cache::Provider>,
    connections: &ConnectionCatalogs,
) -> HashMap<String, provider_model_cache::Provider> {
    let mut enriched = HashMap::new();
    for (id, connection) in connections {
        let Some(grants) = connection.grants() else {
            continue;
        };
        #[cfg(not(target_arch = "wasm32"))]
        let metadata = match connection {
            ConnectionCatalog::Selected {
                public_metadata: Some(metadata),
                profile: Some(profile),
                ..
            } => metadata.providers.get(profile.provider_id()),
            _ => None,
        };
        #[cfg(target_arch = "wasm32")]
        let metadata: Option<&provider_model_cache::Provider> = None;
        let metadata = match connection {
            ConnectionCatalog::Selected { snapshot, .. } => {
                snapshot.public_models.as_deref().or(metadata)
            }
            ConnectionCatalog::Unavailable => metadata,
        };
        let provider = enriched.entry(id.clone()).or_insert_with(|| {
            models_dev.get(id).cloned().unwrap_or_else(|| provider_model_cache::Provider {
                id: id.clone(),
                name: metadata.map(|provider| provider.name.clone()).unwrap_or_else(|| id.clone()),
                protocols: None,
                npm: None,
                api: None,
                env: Vec::new(),
                adapter: None,
                models: HashMap::new(),
            })
        });
        for model_id in &grants.model_ids {
            if let Some(model) = metadata.and_then(|provider| provider.models.get(model_id)) {
                provider.models.insert(model_id.clone(), model.clone());
            } else {
                provider.models.entry(model_id.clone()).or_insert_with(|| {
                    serde_json::from_value(serde_json::json!({
                        "id": model_id,
                        "name": model_id,
                        "modalities": { "input": ["text"], "output": ["text"] },
                    }))
                    .expect("valid default model metadata")
                });
            }
        }
    }
    enriched
}

pub(crate) fn project_connections(
    runtime: &mut State,
    settings: &mut State,
    connections: &ConnectionCatalogs,
    configured: &[(String, serde_json::Value)],
) {
    for (id, connection) in connections {
        let Some(runtime_provider) = runtime.providers.get_mut(id) else {
            continue;
        };
        let settings_provider = settings.providers.get_mut(id).expect("shared provider baseline");
        let configured_provider =
            configured.iter().find(|(provider, _)| provider == id).map(|(_, value)| value);
        let configured_models = configured_provider.and_then(|value| value["models"].as_object());
        let grants = connection.grants();
        let binding = match connection {
            ConnectionCatalog::Selected { key, .. } => Some(ModelConnectionRef {
                id: key.connection_id.clone(),
                revision: key.binding_revision.clone(),
            }),
            ConnectionCatalog::Unavailable => None,
        };
        let manual_api_key = matches!(
            connection, ConnectionCatalog::Selected { key, .. } if key.method_id == "api-key"
        );
        runtime_provider.key = None;
        runtime_provider.env.clear();
        settings_provider.key = None;
        settings_provider.options.clear();
        if binding.is_some() {
            runtime_provider.source = ProviderSource::Api;
            settings_provider.source = ProviderSource::Api;
        }
        let deployment_names = matches!(
            connection, ConnectionCatalog::Selected { snapshot, .. } if snapshot.public_models.is_some()
        );
        settings_provider.models.retain(|model_id, model| {
            let configured = configured_models.and_then(|models| models.get(model_id));
            let lower_id;
            let deployment_id = if deployment_names {
                lower_id = model.api.id.to_ascii_lowercase();
                &lower_id
            } else {
                &model.api.id
            };
            let authorized = grants.is_some_and(|grants| grants.model_ids.contains(deployment_id));
            if !authorized && configured.is_none() {
                return false;
            }

            let explicitly_disabled = configured.is_some_and(|entry| entry["status"] != "active");
            let model_override = grants.and_then(|grants| grants.overrides.get(deployment_id));
            let endpoint = grants
                .and_then(|grants| match model_override {
                    Some(entry) => entry.endpoint.as_ref(),
                    None => grants.endpoint.as_ref(),
                })
                .filter(|_| authorized);
            if let Some(entry) = model_override {
                model.capabilities.toolcall = entry.tools;
                model.capabilities.native_tool_search = false;
                model.capabilities.input.image = entry.vision;
                model.capabilities.input.audio = false;
                model.capabilities.input.video = false;
                model.capabilities.input.pdf = false;
                model.capabilities.attachment = entry.vision;
                model.capabilities.reasoning = entry.reasoning;
                if let Some(output) = entry.output_limit {
                    model.limit.output = output;
                }
                if let Some(context) = entry.context_limit {
                    model.limit.context = context;
                }
                if let Some(input) = entry.input_limit.filter(|input| *input > 0) {
                    model.limit.input = Some(input.min(model.limit.context));
                } else if entry.context_limit.is_some() || entry.output_limit.is_some() {
                    let available = model_state::input_window_from_context(
                        model.limit.context,
                        model.limit.output,
                    );
                    model.limit.input = Some(
                        model
                            .limit
                            .input
                            .filter(|input| *input > 0)
                            .map_or(available, |input| input.min(available)),
                    );
                }
                if let Some(options) = &entry.reasoning_options {
                    model.capabilities.reasoning_options = Some(options.clone());
                }
                if !entry.reasoning {
                    model.capabilities.reasoning_options = Some(Vec::new());
                    model.variants.clear();
                }
            }
            let active = endpoint.is_some() && !explicitly_disabled;
            model.status = if active {
                "active"
            } else if !authorized {
                "unavailable"
            } else if endpoint.is_none() {
                "authorized"
            } else {
                "disabled"
            }
            .to_owned();
            if let Some(endpoint) = endpoint {
                let upstream_id =
                    if deployment_names { endpoint.id.clone() } else { model.api.id.clone() };
                model.api = endpoint.clone();
                model.api.id = upstream_id;
                if endpoint.protocols.is_none()
                    && model_override.is_none()
                    && manual_api_key
                    && let Some(provider) = configured_provider
                {
                    model_state::apply_standard_provider_protocols(&mut model.api, provider);
                }
            } else {
                model.api.url.clear();
                model.api.protocols = None;
            }
            if active && let Some(runtime_model) = runtime_provider.models.get_mut(model_id) {
                runtime_model.api = model.api.clone();
                runtime_model.status.clone_from(&model.status);
                runtime_model.headers.clear();
                if model_override.is_some() {
                    runtime_model.capabilities = model.capabilities.clone();
                    runtime_model.variants.clone_from(&model.variants);
                    runtime_model.limit.clone_from(&model.limit);
                }
                let capabilities = &mut runtime_model.capabilities;
                capabilities
                    .catalog_execution
                    .get_or_insert_with(|| CatalogExecutionCapabilities {
                        input: Some(capabilities.input.clone()),
                        tool_calls_unsupported: !capabilities.toolcall,
                        connection: None,
                    })
                    .connection = binding.clone();
            }
            model.headers.clear();
            model.options.clear();
            true
        });
        runtime_provider.models.retain(|id, _| {
            settings_provider.models.get(id).is_some_and(|model| model.status == "active")
        });
    }
}

pub struct DeploymentCatalog {
    pub adapter: String,
    pub catalog: ModelCatalogReadResponse,
}

pub type DeploymentCatalogs = BTreeMap<String, DeploymentCatalog>;

pub fn revisions(catalogs: &DeploymentCatalogs) -> impl Iterator<Item = (&str, &str)> {
    catalogs.iter().map(|(id, entry)| (id.as_str(), entry.catalog.revision.as_str()))
}

pub fn project_runtime(
    state: &mut State,
    catalogs: &DeploymentCatalogs,
) -> HashMap<String, String> {
    let mut defaults = HashMap::new();
    for (id, deployment) in catalogs {
        let provider = state.providers.get_mut(id).expect("bound provider is configured");
        provider.models = deployment
            .catalog
            .items
            .iter()
            .map(|row| {
                let model = project_model(id, &deployment.adapter, row);
                (model.id.clone(), model)
            })
            .collect();
        if let Some(default) = deployment.catalog.default_model_id.as_ref()
            && provider.models.contains_key(default.as_ref())
        {
            defaults.insert(id.clone(), default.as_ref().to_owned());
        }
    }
    defaults
}

pub fn project_aliases(state: &mut State, catalogs: &DeploymentCatalogs) {
    for (id, deployment) in catalogs {
        let provider = state.providers.get_mut(id).expect("bound provider is configured");
        for row in &deployment.catalog.items {
            if let Some(alias) = row.display_alias.as_ref() {
                let model = provider
                    .models
                    .get_mut(row.identity.model_id.as_ref())
                    .expect("runtime projection contains saved row");
                model.name.clone_from(alias);
            }
        }
    }
}

pub fn project_model(provider_id: &str, adapter: &str, row: &ModelCatalogEntry) -> Model {
    let id = row.identity.model_id.as_ref();
    let metadata = &row.metadata;
    let declared =
        app_model_catalog::capabilities::resolve_model_capabilities(id, None, metadata, false);
    let mut capabilities = default_model_capabilities();
    capabilities.toolcall = declared.tool_calls == ModelCapabilityState::Supported;
    capabilities.reasoning = declared.reasoning == ModelCapabilityState::Supported;
    capabilities.reasoning_options = Some(
        declared
            .reasoning_efforts
            .filter(|_| capabilities.reasoning)
            .map(|values| vec![ReasoningOption::Effort { values: values.to_vec() }])
            .unwrap_or_default(),
    );
    if let Some(input) = &metadata.input_modalities {
        capabilities.input = modalities(input);
        capabilities.attachment = capabilities.input.image
            || capabilities.input.audio
            || capabilities.input.video
            || capabilities.input.pdf;
    }
    if let Some(output) = &metadata.output_modalities {
        capabilities.output = modalities(output);
    }
    capabilities.catalog_execution = Some(CatalogExecutionCapabilities {
        input: metadata.input_modalities.as_ref().map(|_| capabilities.input.clone()),
        tool_calls_unsupported: declared.tool_calls == ModelCapabilityState::Unsupported,
        connection: None,
    });
    let cost = metadata.cost.as_ref();
    let context = metadata.context_window.unwrap_or_else(|| {
        DEFAULT_MODEL_CONTEXT_LIMIT
            .max(metadata.max_output_tokens.unwrap_or_default().saturating_add(1))
    });
    let output = metadata
        .max_output_tokens
        .unwrap_or_else(|| DEFAULT_MODEL_OUTPUT_LIMIT.min(context.saturating_sub(1)));
    let limit = ModelLimit { context, input: Some(context.saturating_sub(output)), output };
    Model {
        id: id.into(),
        provider_id: provider_id.into(),
        api: ApiInfo {
            protocols: None,
            id: id.into(),
            url: row.identity.deployment.endpoint.clone(),
            adapter: adapter.into(),
        },
        name: id.into(),
        family: None,
        capabilities,
        cost: ModelCost {
            input: cost.map_or(0.0, |cost| cost.input),
            output: cost.map_or(0.0, |cost| cost.output),
            cache: ModelCostCache {
                read: cost.and_then(|cost| cost.cache_read).unwrap_or_default(),
                write: cost.and_then(|cost| cost.cache_write).unwrap_or_default(),
            },
            experimental_over_200k: None,
        },
        limit,
        status: "active".into(),
        options: HashMap::new(),
        headers: HashMap::new(),
        release_date: String::new(),
        variants: HashMap::new(),
    }
}

fn modalities(values: &[String]) -> CapabilityIO {
    let contains = |name| values.iter().any(|value| value == name);
    CapabilityIO {
        text: contains("text"),
        audio: contains("audio"),
        image: contains("image"),
        video: contains("video"),
        pdf: contains("pdf"),
    }
}

pub fn read_with(
    config: &agent_config::runtime::Config,
    mut read: impl FnMut(
        &vw_api_model_catalog::ModelCatalogIdentity,
    ) -> Result<
        vw_api_model_catalog::ModelCatalogReadResponse,
        agent_config::runtime::Error,
    >,
) -> Result<DeploymentCatalogs, agent_config::runtime::Error> {
    use agent_config::runtime::Error;
    use serde_json::Value;
    use vw_api_model_catalog::ModelCatalogIdentity;
    let mut bindings = Vec::new();
    for (provider_id, provider) in &config.providers {
        let Some(binding) = provider.get("model_catalog") else { continue };
        app_provider_validation::validate_identity(provider_id).map_err(Error::Invalid)?;
        let deployment: ModelCatalogIdentity = serde_json::from_value(binding.clone())
            .map_err(|_| Error::Invalid("invalid runtime model catalog binding".into()))?;
        if matches!(provider_id.as_str(), "shiju" | "acp")
            || provider.get("api").and_then(Value::as_str) != Some(deployment.endpoint.as_str())
        {
            return Err(Error::Invalid(
                "runtime model catalog requires the same configured endpoint on a custom provider"
                    .into(),
            ));
        }
        let adapter = provider.get("adapter").and_then(Value::as_str).unwrap_or_default();
        if !matches!(adapter, "openai" | "openai-compatible" | "openai-responses" | "anthropic") {
            return Err(Error::Invalid("unsupported runtime model catalog adapter".into()));
        }
        bindings.push((provider_id.clone(), adapter.to_string(), deployment));
    }

    bindings
        .into_iter()
        .map(|(id, adapter, deployment)| {
            let catalog = read(&deployment)?;
            Ok((id, DeploymentCatalog { adapter, catalog }))
        })
        .collect()
}
