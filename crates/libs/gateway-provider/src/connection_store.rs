//! A scoped store for connection references and selections.

use std::{collections::BTreeMap, path::Path};

use agent_database::GlobalDatabase;
use app_settings_store::settings_store::GatewaySettingsStore;
use gateway_types::ApiError;
use model_types::ProviderConnectionSummary;
use secret_store::secrets::SecretStore;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use vw_api_transport::id::TenantScope;

use super::API_KEY_METHOD_ID;

const NAMESPACE: &str = "model_provider.connections";
const OPENAI_PROVIDER_ID: &str = "openai";
pub const CHATGPT_METHOD_ID: &str = "chatgpt-token-sharing";
pub const MANAGED_ACCOUNT_METHOD_ID: &str = "managed-account";

pub struct ConnectionStore {
    settings: GatewaySettingsStore,
    secrets: SecretStore,
}

/// The gateway resolves every member before opening the store.
pub struct ConnectionOwner<'a> {
    pub tenant: &'a TenantScope,
    pub host: &'a str,
    pub directory: &'a str,
}

/// Internal reference held by the gateway. Managed credentials remain with their
/// existing account service. The API key is encrypted before entering the database.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConnectionCredential {
    ApiKey {
        encrypted: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<ApiKeyTarget>,
    },
    PoeOAuth { encrypted: String, expires_at_ms: Option<u64> },
    SnowflakeOAuth { binding: String, encrypted: String },
    DigitalOceanOAuth { encrypted: String },
    Managed { principal: String, account_id: String },
    GitLabOAuth { instance: String, subject: u64, encrypted: String },
    GitLabPat { instance: String, subject: u64, encrypted: String },
    Environment,
    BedrockProfile { profile: Option<String>, region: String, principal: String },
    AzureCli { binding: AzureCliBinding },
    VertexAdc { binding: VertexAdcBinding },
}

/// The user and resource authorized through the gateway's existing Azure CLI login.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AzureCliBinding {
    pub tenant_id: String,
    pub subscription_id: String,
    pub resource_id: String,
    pub subdomain: String,
    pub principal: String,
}

/// The gateway's selected Vertex resource and impersonated service account.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VertexAdcBinding {
    pub project: String,
    pub location: String,
    pub service_account: String,
}

/// Where this key was authorized to be used when saved.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiKeyTarget {
    pub url: String,
    pub adapter: String,
}

/// Internal selection read atomically with its credential and revision.
#[derive(Clone, PartialEq, Eq)]
pub struct SelectedConnection {
    pub summary: ProviderConnectionSummary,
    pub revision: String,
    pub credential: ConnectionCredential,
}

#[derive(Serialize, Deserialize)]
struct Record {
    id: String,
    provider_id: String,
    method_id: String,
    credential: ConnectionCredential,
    #[serde(default)]
    revision: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Records {
    connections: Vec<Record>,
    selections: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    selection_revisions: BTreeMap<String, BTreeMap<String, String>>,
    // Default for this owner when a directory has no OpenAI selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chatgpt_selection: Option<DefaultSelection>,
    // Owner defaults for endpoint-bound API keys. Empty IDs preserve revocation.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    api_key_defaults: BTreeMap<String, DefaultSelection>,
}

#[derive(Serialize, Deserialize)]
struct DefaultSelection {
    id: String,
    revision: String,
}

impl Record {
    fn is_openai_account(&self, method_id: &str) -> bool {
        self.provider_id == OPENAI_PROVIDER_ID
            && self.method_id == method_id
            && matches!(self.credential, ConnectionCredential::Managed { .. })
    }

    fn is_bound_api_key(&self) -> bool {
        self.method_id == API_KEY_METHOD_ID
            && matches!(self.credential, ConnectionCredential::ApiKey { target: Some(_), .. })
    }
}

impl Records {
    fn selection_revision(&self, directory: &str, provider_id: &str) -> &str {
        self.selection_revisions
            .get(directory)
            .and_then(|revisions| revisions.get(provider_id))
            .map(String::as_str)
            .unwrap_or_default()
    }

    fn selection(&self, directory: &str, provider_id: &str) -> Option<(&str, &str)> {
        if let Some(id) =
            self.selections.get(directory).and_then(|providers| providers.get(provider_id))
        {
            return Some((id, self.selection_revision(directory, provider_id)));
        }
        self.chatgpt_selection
            .as_ref()
            .filter(|_| provider_id == OPENAI_PROVIDER_ID)
            .or_else(|| self.api_key_defaults.get(provider_id))
            .map(|selection| (selection.id.as_str(), selection.revision.as_str()))
    }

    fn restore_chatgpt_selection(&mut self) {
        if self.chatgpt_selection.is_some() {
            return;
        }
        // Older stores only recorded directory selections. Restore a default when
        // their OpenAI choices agree on a saved ChatGPT connection.
        let mut choices = self.selections.iter().filter_map(|(directory, providers)| {
            providers.get(OPENAI_PROVIDER_ID).map(|id| (directory, id))
        });
        let Some((directory, id)) = choices.next() else {
            return;
        };
        if choices.all(|(_, other)| other == id)
            && self
                .connections
                .iter()
                .any(|record| record.id == *id && record.is_openai_account(CHATGPT_METHOD_ID))
        {
            self.chatgpt_selection = Some(DefaultSelection {
                id: id.clone(),
                revision: self.selection_revision(directory, OPENAI_PROVIDER_ID).to_owned(),
            });
        }
    }

    fn restore_api_key_defaults(&mut self) {
        for record in self.connections.iter().filter(|record| record.is_bound_api_key()) {
            if self.api_key_defaults.contains_key(&record.provider_id) {
                continue;
            }
            // A legacy selection can be inherited only if every explicit directory choice agrees.
            let mut choices = self.selections.iter().filter_map(|(directory, providers)| {
                providers.get(&record.provider_id).map(|id| (directory, id))
            });
            if let Some((directory, id)) = choices.next()
                && id == &record.id
                && choices.all(|(_, other)| other == id)
            {
                let revision = self.selection_revision(directory, &record.provider_id).to_owned();
                self.api_key_defaults.insert(
                    record.provider_id.clone(),
                    DefaultSelection { id: id.clone(), revision },
                );
            }
        }
    }

    fn summary(&self, record: &Record, directory: &str) -> ProviderConnectionSummary {
        let (inference_available, account_provider, billing_unit) = match &record.credential {
            ConnectionCredential::PoeOAuth { expires_at_ms, .. } => (
                Some(expires_at_ms.is_none_or(|expires| u128::from(expires) > now_ms())),
                Some("poe".into()),
                Some("points".into()),
            ),
            _ => (None, None, None),
        };
        let account_scope = match &record.credential {
            ConnectionCredential::ApiKey { target: Some(target), .. }
                if record.provider_id == "snowflake-cortex" && record.method_id == "snowflake-pat" =>
            {
                target.url.strip_prefix("https://")
                    .and_then(|url| url.strip_suffix(".snowflakecomputing.com/api/v2/cortex/v1"))
                    .map(str::to_owned)
            }
            _ => None,
        };
        ProviderConnectionSummary {
            inference_available,
            account_provider,
            account_scope,
            billing_unit,
            connection_id: record.id.clone(),
            provider_id: record.provider_id.clone(),
            method_id: record.method_id.clone(),
            selected: self
                .selection(directory, &record.provider_id)
                .is_some_and(|(id, _)| id == record.id),
        }
    }

    fn remove(&mut self, position: usize) {
        let record = self.connections.remove(position);
        for providers in self.selections.values_mut() {
            if let Some(id) = providers.get_mut(&record.provider_id)
                && *id == record.id
            {
                // Keep an explicit revoked selection so a legacy credential cannot take over.
                id.clear();
            }
        }
        if let Some(selection) = &mut self.chatgpt_selection
            && selection.id == record.id
        {
            // Preserve revocation for directories that inherited this connection.
            selection.id.clear();
        }
        if let Some(selection) = self.api_key_defaults.get_mut(&record.provider_id)
            && selection.id == record.id
        {
            selection.id.clear();
        }
    }

    fn select(&mut self, directory: &str, position: usize) {
        let record = &self.connections[position];
        // Keep a running relay valid when the desktop reapplies the same selection.
        let mut previous = self.selection(directory, &record.provider_id)
            .filter(|(id, _)| *id == record.id)
            .map(|(_, revision)| revision.to_owned());
        let chatgpt = record.is_openai_account(CHATGPT_METHOD_ID);
        if chatgpt {
            if self.chatgpt_selection.as_ref().is_none_or(|choice| choice.id != record.id) {
                previous = None;
            }
            // A fresh ChatGPT choice replaces earlier managed-account choices that
            // could take over again when the desktop restores another directory.
            for (directory, providers) in &mut self.selections {
                if let Some(id) = providers.get(OPENAI_PROVIDER_ID)
                    && self.connections.iter().any(|record| {
                        record.id == *id && record.is_openai_account(MANAGED_ACCOUNT_METHOD_ID)
                    })
                {
                    previous = None;
                    providers.remove(OPENAI_PROVIDER_ID);
                    if let Some(revisions) = self.selection_revisions.get_mut(directory) {
                        revisions.remove(OPENAI_PROVIDER_ID);
                    }
                }
            }
        }
        let revision = previous.unwrap_or_else(|| Uuid::new_v4().to_string());
        self.selections
            .entry(directory.to_owned())
            .or_default()
            .insert(record.provider_id.clone(), record.id.clone());
        if chatgpt {
            self.chatgpt_selection =
                Some(DefaultSelection { id: record.id.clone(), revision: revision.clone() });
        }
        if record.is_bound_api_key()
            && self
                .api_key_defaults
                .get(&record.provider_id)
                .is_none_or(|choice| choice.id.is_empty())
        {
            self.api_key_defaults.insert(
                record.provider_id.clone(),
                DefaultSelection { id: record.id.clone(), revision: revision.clone() },
            );
        }
        self.selection_revisions
            .entry(directory.to_owned())
            .or_default()
            .insert(record.provider_id.clone(), revision);
    }
}

impl ConnectionStore {
    pub fn new(database: GlobalDatabase, private_root: &Path) -> Result<Self, ApiError> {
        Ok(Self {
            settings: GatewaySettingsStore::new(database).map_err(|_| unavailable())?,
            secrets: SecretStore::new(private_root, true),
        })
    }

    pub fn list(
        &self,
        owner: &ConnectionOwner<'_>,
    ) -> Result<Vec<ProviderConnectionSummary>, ApiError> {
        let records = self.read(owner)?;
        Ok(records
            .connections
            .iter()
            .map(|record| records.summary(record, owner.directory))
            .collect())
    }

    pub fn catalog_connections(
        &self,
        owner: &ConnectionOwner<'_>,
    ) -> Result<BTreeMap<String, Option<SelectedConnection>>, ApiError> {
        let records = self.read(owner)?;
        let mut selected = records
            .selections
            .get(owner.directory)
            .into_iter()
            .flat_map(|providers| providers.keys())
            .chain(records.api_key_defaults.keys())
            .map(|id| (id.clone(), None))
            .collect::<BTreeMap<_, _>>();
        if records.chatgpt_selection.is_some() {
            selected.entry(OPENAI_PROVIDER_ID.to_owned()).or_insert(None);
        }
        for record in &records.connections {
            if let Some((id, selection_revision)) =
                records.selection(owner.directory, &record.provider_id)
                && id == record.id
            {
                selected.insert(
                    record.provider_id.clone(),
                    Some(SelectedConnection {
                        revision: format!("{selection_revision}:{}", record.revision),
                        summary: records.summary(record, owner.directory),
                        credential: record.credential.clone(),
                    }),
                );
            }
        }
        Ok(selected)
    }

    pub fn list_with_credentials(
        &self,
        owner: &ConnectionOwner<'_>,
    ) -> Result<Vec<(ProviderConnectionSummary, ConnectionCredential)>, ApiError> {
        let mut records = self.read(owner)?;
        let connections = std::mem::take(&mut records.connections);
        Ok(connections
            .into_iter()
            .map(|record| {
                let summary = records.summary(&record, owner.directory);
                (summary, record.credential)
            })
            .collect())
    }

    pub fn save_api_key(
        &self,
        owner: &ConnectionOwner<'_>,
        provider_id: &str,
        method_id: &str,
        key: &str,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        self.save_api_key_for_target(owner, provider_id, method_id, key, None, select)
    }

    pub fn save_api_key_for_target(
        &self,
        owner: &ConnectionOwner<'_>,
        provider_id: &str,
        method_id: &str,
        key: &str,
        target: Option<ApiKeyTarget>,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        let key = key.trim();
        if key.is_empty() || key.len() > 8192 || key.chars().any(char::is_control) {
            return Err(ApiError::bad_request("invalid API key"));
        }
        let encrypted = self.secrets.encrypt(key).map_err(|_| unavailable())?;
        self.save(
            owner,
            provider_id,
            method_id,
            ConnectionCredential::ApiKey { encrypted, target },
            select,
        )
    }

    pub fn save_poe_oauth(
        &self,
        owner: &ConnectionOwner<'_>,
        key: &str,
        expires_at_ms: Option<u64>,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        let encrypted = self.secrets.encrypt(key).map_err(|_| unavailable())?;
        self.save(
            owner,
            "poe",
            "poe-browser",
            ConnectionCredential::PoeOAuth { encrypted, expires_at_ms },
            select,
        )
    }

    pub fn save_environment(
        &self,
        owner: &ConnectionOwner<'_>,
        provider_id: &str,
        method_id: &str,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        self.save(owner, provider_id, method_id, ConnectionCredential::Environment, select)
    }

    pub fn save_bedrock_profile(
        &self,
        owner: &ConnectionOwner<'_>,
        profile: Option<String>,
        region: String,
        principal: String,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        self.save(
            owner,
            "amazon-bedrock",
            "bedrock-aws-profile",
            ConnectionCredential::BedrockProfile { profile, region, principal },
            select,
        )
    }

    pub fn save_vertex_adc(
        &self,
        owner: &ConnectionOwner<'_>,
        provider_id: &str,
        method_id: &str,
        binding: VertexAdcBinding,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        self.save(owner, provider_id, method_id, ConnectionCredential::VertexAdc { binding }, select)
    }

    pub fn save_azure_cli(
        &self,
        owner: &ConnectionOwner<'_>,
        provider_id: &str,
        method_id: &str,
        binding: AzureCliBinding,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        self.save(owner, provider_id, method_id, ConnectionCredential::AzureCli { binding }, select)
    }

    /// The adapter must verify the reference in the existing credential owner's
    /// account store before calling this method.
    pub fn save_managed(
        &self,
        owner: &ConnectionOwner<'_>,
        provider_id: &str,
        method_id: &str,
        principal: String,
        account_id: String,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        self.save_managed_connection(owner, provider_id, method_id, principal, account_id, false)
    }

    pub fn save_managed_connection(
        &self,
        owner: &ConnectionOwner<'_>,
        provider_id: &str,
        method_id: &str,
        principal: String,
        account_id: String,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        self.save(
            owner,
            provider_id,
            method_id,
            ConnectionCredential::Managed { principal, account_id },
            select,
        )
    }

    pub fn save_digitalocean_oauth(
        &self,
        owner: &ConnectionOwner<'_>,
        grant: &str,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        let encrypted = self.secrets.encrypt(grant).map_err(|_| unavailable())?;
        self.save(
            owner,
            "digitalocean",
            "digitalocean-browser",
            ConnectionCredential::DigitalOceanOAuth { encrypted },
            select,
        )
    }

    /// Persist the rotated grant without changing the selected account's revision.
    pub fn rotate_digitalocean_oauth(
        &self,
        owner: &ConnectionOwner<'_>,
        id: &str,
        previous: &str,
        grant: &str,
    ) -> Result<(), ApiError> {
        let replacement = self.secrets.encrypt(grant).map_err(|_| unavailable())?;
        self.update(owner, |records| {
            let record = records.connections.iter_mut().find(|record| record.id == id);
            match record.map(|record| &mut record.credential) {
                Some(ConnectionCredential::DigitalOceanOAuth { encrypted })
                    if encrypted == previous =>
                {
                    *encrypted = replacement;
                    Ok(())
                }
                _ => Err(ApiError::conflict("DigitalOcean model connection changed")),
            }
        })
    }

    pub fn save_snowflake_oauth(
        &self,
        owner: &ConnectionOwner<'_>,
        binding: String,
        grant: &str,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        let encrypted = self.secrets.encrypt(grant).map_err(|_| unavailable())?;
        self.save(
            owner,
            "snowflake-cortex",
            "snowflake-browser",
            ConnectionCredential::SnowflakeOAuth { binding, encrypted },
            select,
        )
    }

    /// Replace only the grant that initiated refresh. Selection revisions stay stable.
    pub fn rotate_snowflake_oauth(
        &self,
        owner: &ConnectionOwner<'_>,
        id: &str,
        previous: &str,
        grant: &str,
    ) -> Result<(), ApiError> {
        let replacement = self.secrets.encrypt(grant).map_err(|_| unavailable())?;
        self.update(owner, |records| {
            let record = records.connections.iter_mut().find(|record| record.id == id);
            match record.map(|record| &mut record.credential) {
                Some(ConnectionCredential::SnowflakeOAuth { encrypted, .. })
                    if encrypted == previous =>
                {
                    *encrypted = replacement;
                    Ok(())
                }
                _ => Err(ApiError::conflict("Snowflake model connection changed")),
            }
        })
    }

    pub fn save_gitlab_pat(
        &self,
        owner: &ConnectionOwner<'_>,
        instance: String,
        subject: u64,
        key: &str,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        let encrypted = self.secrets.encrypt(key).map_err(|_| unavailable())?;
        self.save(
            owner,
            "gitlab",
            "gitlab-duo-pat",
            ConnectionCredential::GitLabPat { instance, subject, encrypted },
            select,
        )
    }

    pub fn save_gitlab_oauth(
        &self,
        owner: &ConnectionOwner<'_>,
        instance: String,
        subject: u64,
        grant: &str,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        let encrypted = self.secrets.encrypt(grant).map_err(|_| unavailable())?;
        self.save(
            owner,
            "gitlab",
            "gitlab-duo-oauth",
            ConnectionCredential::GitLabOAuth { instance, subject, encrypted },
            select,
        )
    }

    /// Replace a rotating grant without changing the account or resurrecting a removed connection.
    pub fn rotate_gitlab_oauth(
        &self,
        owner: &ConnectionOwner<'_>,
        id: &str,
        previous: &str,
        grant: &str,
    ) -> Result<(), ApiError> {
        let replacement = self.secrets.encrypt(grant).map_err(|_| unavailable())?;
        self.update(owner, |records| {
            let record = records.connections.iter_mut().find(|record| record.id == id);
            match record.map(|record| &mut record.credential) {
                Some(ConnectionCredential::GitLabOAuth { encrypted, .. }) if encrypted == previous => {
                    *encrypted = replacement;
                    Ok(())
                }
                _ => Err(ApiError::conflict("GitLab model connection changed")),
            }
        })
    }

    fn save(
        &self,
        owner: &ConnectionOwner<'_>,
        provider_id: &str,
        method_id: &str,
        credential: ConnectionCredential,
        select: bool,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        self.update(owner, |records| {
            let found = records.connections.iter().position(|record| {
                record.provider_id == provider_id
                    && record.method_id == method_id
                    && match (&record.credential, &credential) {
                        (
                            ConnectionCredential::ApiKey { target, .. },
                            ConnectionCredential::ApiKey { target: next, .. },
                        ) => method_id != "snowflake-pat" || target == next,
                        (
                            ConnectionCredential::PoeOAuth { .. },
                            ConnectionCredential::PoeOAuth { .. },
                        ) => true,
                        (
                            ConnectionCredential::GitLabOAuth { instance, subject, .. },
                            ConnectionCredential::GitLabOAuth {
                                instance: next_instance, subject: next_subject, ..
                            },
                        ) => instance == next_instance && subject == next_subject,
                        (
                            ConnectionCredential::GitLabPat { instance, subject, .. },
                            ConnectionCredential::GitLabPat {
                                instance: next_instance, subject: next_subject, ..
                            },
                        ) => instance == next_instance && subject == next_subject,
                        (
                            ConnectionCredential::SnowflakeOAuth { binding, .. },
                            ConnectionCredential::SnowflakeOAuth { binding: next, .. },
                        ) => binding == next,
                        (current, incoming) => current == incoming,
                    }
            });
            let position = if let Some(position) = found {
                let record = &mut records.connections[position];
                record.credential = credential;
                record.revision = Uuid::new_v4().to_string();
                if !record.is_bound_api_key()
                    && let Some(selection) = records.api_key_defaults.get_mut(provider_id)
                    && selection.id == record.id
                {
                    selection.id.clear();
                }
                position
            } else {
                records.connections.push(Record {
                    id: Uuid::new_v4().to_string(),
                    provider_id: provider_id.to_owned(),
                    method_id: method_id.to_owned(),
                    credential,
                    revision: Uuid::new_v4().to_string(),
                });
                records.connections.len() - 1
            };
            if select {
                records.select(owner.directory, position);
            }
            Ok(records.summary(&records.connections[position], owner.directory))
        })
    }

    pub fn select(
        &self,
        owner: &ConnectionOwner<'_>,
        id: &str,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        self.update(owner, |records| {
            let position = records
                .connections
                .iter()
                .position(|record| record.id == id)
                .ok_or_else(missing)?;
            records.select(owner.directory, position);
            Ok(records.summary(&records.connections[position], owner.directory))
        })
    }

    pub fn disconnect(&self, owner: &ConnectionOwner<'_>, id: &str) -> Result<bool, ApiError> {
        self.update(owner, |records| {
            let position = records
                .connections
                .iter()
                .position(|record| record.id == id)
                .ok_or_else(missing)?;
            records.remove(position);
            Ok(true)
        })
    }

    /// The legacy deletion route addresses the API-key slot by provider.
    pub fn remove_api_key(
        &self,
        owner: &ConnectionOwner<'_>,
        provider_id: &str,
        method_id: &str,
    ) -> Result<bool, ApiError> {
        self.update(owner, |records| {
            if let Some(position) = records.connections.iter().position(|record| {
                record.provider_id == provider_id
                    && record.method_id == method_id
                    && matches!(record.credential, ConnectionCredential::ApiKey { .. })
            }) {
                records.remove(position);
            }
            Ok(true)
        })
    }

    /// Resolve a connection only through its exact gateway owner and provider.
    pub fn credential(
        &self,
        owner: &ConnectionOwner<'_>,
        provider_id: &str,
        id: &str,
    ) -> Result<ConnectionCredential, ApiError> {
        let (summary, credential) = self.connection(owner, id)?;
        if summary.provider_id != provider_id {
            return Err(missing());
        }
        Ok(credential)
    }

    pub fn connection(
        &self,
        owner: &ConnectionOwner<'_>,
        id: &str,
    ) -> Result<(ProviderConnectionSummary, ConnectionCredential), ApiError> {
        let mut records = self.read(owner)?;
        let position =
            records.connections.iter().position(|record| record.id == id).ok_or_else(missing)?;
        let summary = records.summary(&records.connections[position], owner.directory);
        Ok((summary, records.connections.swap_remove(position).credential))
    }

    pub fn open_api_key(&self, encrypted: &str) -> Result<String, ApiError> {
        if !encrypted.starts_with("enc2:") {
            return Err(unavailable());
        }
        self.secrets.decrypt(encrypted).map_err(|_| unavailable())
    }

    /// Admit a synchronous step while selection changes and key rotation are
    /// excluded by the same transaction used by connection writers.
    pub fn with_current_selection<T>(
        &self,
        owner: &ConnectionOwner<'_>,
        expected: &SelectedConnection,
        step: impl FnOnce(&ConnectionCredential) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        let key = owner_key(owner)?;
        let provider = &expected.summary.provider_id;
        self.settings
            .update_with_preimages(owner.tenant, NAMESPACE, &key, &[], |current| {
                let records = Self::decode(current)?;
                let selected = records.selection(owner.directory, provider)
                    .and_then(|(id, revision)| {
                        records.connections.iter().find(|record| {
                            record.id == id
                                && record.provider_id == *provider
                                && record.method_id == expected.summary.method_id
                                && record.id == expected.summary.connection_id
                                && format!("{revision}:{}", record.revision) == expected.revision
                                && record.credential == expected.credential
                        })
                    });
                let result = match selected {
                    Some(selected) => step(&selected.credential),
                    None => Err(ApiError::conflict("model connection changed or was removed")),
                };
                Ok((result, None))
            })
            .map_err(|_| unavailable())?
    }

    fn read(&self, owner: &ConnectionOwner<'_>) -> Result<Records, ApiError> {
        let key = owner_key(owner)?;
        let value = self.settings.get(owner.tenant, NAMESPACE, &key).map_err(|_| unavailable())?;
        Self::decode(value.as_deref()).map_err(|_| unavailable())
    }

    fn update<T>(
        &self,
        owner: &ConnectionOwner<'_>,
        update: impl FnOnce(&mut Records) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        let key = owner_key(owner)?;
        self.settings
            .update_with_preimages(owner.tenant, NAMESPACE, &key, &[], |current| {
                let mut records = Self::decode(current)?;
                match update(&mut records) {
                    Ok(result) => Ok((Ok(result), Some(serde_json::to_string(&records)?))),
                    Err(error) => Ok((Err(error), None)),
                }
            })
            .map_err(|_| unavailable())?
    }

    fn decode(value: Option<&str>) -> serde_json::Result<Records> {
        let mut records: Records = value.map(serde_json::from_str).transpose()?.unwrap_or_default();
        records.restore_chatgpt_selection();
        records.restore_api_key_defaults();
        Ok(records)
    }
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn owner_key(owner: &ConnectionOwner<'_>) -> Result<String, ApiError> {
    serde_json::to_string(&(owner.tenant.user_id().as_ref(), owner.host)).map_err(|_| unavailable())
}

fn unavailable() -> ApiError {
    ApiError::internal("model connection storage unavailable")
}

fn missing() -> ApiError {
    ApiError::not_found("model connection not found")
}
