//! Resolve ordinary model relay credentials on the gateway execution host.

use super::{
    API_KEY_METHOD_ID, ApiError, ConnectionCredential, StatusCode, environment_key,
    on_storage_thread, unsupported,
};
#[cfg(target_os = "macos")]
use super::{MANAGED_ACCOUNT_METHOD_ID, managed_codex};

/// Resolve a pay-as-you-go key for native media on the same Model Studio deployment.
pub(crate) async fn dashscope_media_key(model: &model_types::Model) -> Option<String> {
    use llm_runtime::aisdk::media::{deployment_url, is_dashscope_compatible};

    let base = deployment_url(&model.api.url)?;
    if !is_dashscope_compatible(&model.provider_id, &base) {
        return None;
    }
    let binding = model.connection()?.clone();
    let provider = model.provider_id.clone();
    let api = model.api.clone();
    let tenant = crate::session::ui_store::current_tenant_scope();
    let directory = crate::project::instance::directory();
    on_storage_thread(move || {
        let registry = super::chatgpt::open_registry(&tenant, &directory)?;
        let owner = registry.owner();
        let selected = registry
            .store
            .catalog_connections(&owner)?
            .remove(&provider)
            .flatten()
            .filter(|selection| selection.summary.connection_id == binding.id)
            .ok_or_else(unsupported)?;
        let matches_endpoint = |url: &str, adapter: &str| {
            url.trim_end_matches('/') == api.url.trim_end_matches('/') && adapter == api.adapter
        };
        let key = match &selected.credential {
            ConnectionCredential::ApiKey { encrypted, target: Some(target) }
                if selected.summary.method_id == API_KEY_METHOD_ID
                    && selected.revision == binding.revision
                    && matches_endpoint(&target.url, &target.adapter) =>
            {
                registry.store.open_api_key(encrypted)?
            }
            ConnectionCredential::Environment
                if selected.summary.method_id == environment_key::METHOD_ID =>
            {
                let (revision, endpoint, key) = environment_key::catalog(&owner, &selected)?;
                if revision != binding.revision
                    || !matches_endpoint(&endpoint.url, &endpoint.adapter)
                {
                    return Err(unsupported());
                }
                key
            }
            _ => return Err(unsupported()),
        };
        let key = key.trim();
        if !provider_model_discovery::is_real_bearer(key)
            || !super::alibaba_coding::accepts_key(&provider, key)
            || axum::http::HeaderValue::from_str(key).is_err()
        {
            return Err(unsupported());
        }
        Ok(key.to_owned())
    })
    .await
    .ok()
}

/// Open only the exact selection projected into the model catalog. A switch,
/// logout, or credential rotation invalidates an already running tool loop.
pub(crate) async fn credential(
    binding: &model_transport::ConnectionRelayIdentity,
    directory: String,
) -> Result<model_transport::credential::BoundCredential, StatusCode> {
    use model_transport::credential::BoundCredential;
    if binding.relay.provider == super::RETIRED_UMANS_CODING_PLAN {
        return Err(StatusCode::NOT_IMPLEMENTED);
    }
    let provider = binding.relay.provider.clone();
    if !super::scnet_token::available(&provider, &binding.relay.tenant) {
        return Err(StatusCode::FORBIDDEN);
    }
    let azure_target = if provider == super::azure_key::PROVIDER {
        super::manual_key::read_config(&binding.relay.tenant, &directory)
            .await
            .ok()
            .and_then(|config| super::azure_key::target(&config).ok())
    } else {
        None
    };
    let binding = binding.clone();
    let model = binding.relay.model.clone();
    let connection_id = binding.connection_id.clone();
    let credential = on_storage_thread(move || {
        let registry = super::chatgpt::open_registry(&binding.relay.tenant, &directory)?;
        let selected = registry
            .store
            .catalog_connections(&registry.owner())?
            .remove(&binding.relay.provider)
            .flatten()
            .filter(|selected| {
                selected.summary.connection_id == binding.connection_id
                    && (uses_credential_revision(&selected.summary.method_id)
                        || selected.revision == binding.revision)
            })
            .ok_or_else(|| ApiError::conflict("model connection changed or was removed"))?;

        #[cfg(unix)]
        if super::copilot_device::is_method(&selected.summary.method_id) {
            let account = super::copilot_device::selected_account(&registry, &selected)?;
            if account.revision != binding.revision {
                return Err(ApiError::conflict("Copilot model connection changed"));
            }
            return Ok(RelayCredential::Copilot(account));
        }
        if selected.summary.method_id == super::snowflake_oauth::METHOD_ID {
            return super::snowflake_oauth::Account::selected(
                registry.owner().tenant,
                &directory,
                &selected,
            )
            .map(RelayCredential::Snowflake);
        }
        if selected.summary.method_id == super::snowflake_pat::METHOD_ID {
            return super::snowflake_pat::credential(&registry, &selected)
                .map(RelayCredential::SnowflakePat);
        }
        if selected.summary.method_id == super::chatgpt::METHOD_ID {
            return super::chatgpt::selected_account(&registry, &selected.summary, &selected.credential)
                .map(RelayCredential::ChatGpt);
        }
        if selected.summary.method_id == super::vertex_adc::METHOD_ID {
            return super::vertex_adc::Account::selected(&registry.owner(), &selected)
                .map(RelayCredential::VertexAdc);
        }
        if selected.summary.method_id == super::digitalocean_oauth::METHOD_ID {
            return super::digitalocean_oauth::Account::selected(
                registry.owner().tenant,
                &directory,
                &selected,
            )
            .map(RelayCredential::DigitalOcean);
        }
        if selected.summary.method_id == super::azure_entra::METHOD_ID {
            return super::azure_entra::AzureCli::selected(&registry.owner(), &selected)
                .map(RelayCredential::AzureCli);
        }
        if selected.summary.provider_id == super::azure_key::PROVIDER {
            let target = azure_target.ok_or_else(unsupported)?;
            let key = match &selected.credential {
                ConnectionCredential::ApiKey { encrypted, target: Some(saved) }
                    if selected.summary.method_id == API_KEY_METHOD_ID
                        && saved.url == target.as_str() =>
                {
                    registry.store.open_api_key(encrypted)?
                }
                ConnectionCredential::Environment
                    if selected.summary.method_id == environment_key::METHOD_ID =>
                {
                    let (revision, key) = super::azure_key::environment(
                        &registry.owner(), &selected.revision, &target,
                    )?;
                    if revision != binding.revision {
                        return Err(ApiError::conflict("model connection changed or was removed"));
                    }
                    key
                }
                _ => return Err(unsupported()),
            };
            return Ok(RelayCredential::AzureKey { target, key });
        }
        let credential = match selected.credential {
            ConnectionCredential::Environment
                if selected.summary.provider_id == super::bedrock_key::PROVIDER
                    && selected.summary.method_id == environment_key::METHOD_ID =>
            {
                let (revision, endpoint, key) =
                    environment_key::catalog(&registry.owner(), &selected)?;
                if revision != binding.revision {
                    return Err(ApiError::conflict("model connection changed or was removed"));
                }
                RelayCredential::BedrockKey { key, base: endpoint.url }
            }
            ref credential @ ConnectionCredential::PoeOAuth { ref encrypted, .. }
                if selected.summary.method_id == super::poe_oauth::METHOD_ID =>
            {
                super::poe_oauth::check(credential)?;
                RelayCredential::Key(registry.store.open_api_key(encrypted)?)
            }
            ConnectionCredential::Environment
                if selected.summary.method_id == environment_key::METHOD_ID =>
            {
                RelayCredential::Key(environment_key::relay_key(
                    &registry.owner(),
                    &selected,
                    &binding.revision,
                )?)
            }
            ConnectionCredential::ApiKey { encrypted, target: Some(target) }
                if selected.summary.method_id == super::opencode_console_key::METHOD_ID
                    && super::opencode_console_key::matches_target(
                        &selected.summary.provider_id, &target,
                    ) =>
            {
                use sha2::{Digest, Sha256};

                let mut digest = Sha256::new();
                for part in [
                    &binding.connection_id,
                    &binding.revision,
                    &binding.relay.project,
                    &binding.relay.session,
                ] {
                    digest.update(part.as_bytes());
                    digest.update([0]);
                }
                RelayCredential::OpenCodeConsole {
                    key: registry.store.open_api_key(&encrypted)?,
                    session: format!("ses_{}", hex::encode(digest.finalize())),
                }
            }
            ConnectionCredential::ApiKey { encrypted, target: Some(target) }
                if selected.summary.method_id == super::kimi_code::METHOD_ID =>
            {
                let base = super::kimi_code::catalog_base(&selected.summary.provider_id)
                    .filter(|base| *base == target.url)
                    .ok_or_else(unsupported)?;
                RelayCredential::KimiCode { key: registry.store.open_api_key(&encrypted)?, base }
            }
            ConnectionCredential::ApiKey { encrypted, target }
                if selected.summary.provider_id == super::bedrock_key::PROVIDER
                    && selected.summary.method_id == API_KEY_METHOD_ID =>
            {
                let target = target
                    .filter(|target| super::bedrock_key::trusted_base(&target.url, &target.adapter))
                    .ok_or_else(unsupported)?;
                RelayCredential::BedrockKey {
                    key: registry.store.open_api_key(&encrypted)?,
                    base: target.url,
                }
            }
            ConnectionCredential::ApiKey { encrypted, target }
                if selected.summary.method_id == API_KEY_METHOD_ID =>
            {
                if let Some(endpoint) = super::stepfun_plan::target(&selected.summary.provider_id)
                    && !super::stepfun_plan::matches_target(&endpoint, target.as_ref())
                {
                    return Err(unsupported());
                }
                RelayCredential::Key(registry.store.open_api_key(&encrypted)?)
            }
            #[cfg(target_os = "macos")]
            ConnectionCredential::Managed { principal, account_id }
                if selected.summary.provider_id == "openai"
                    && selected.summary.method_id == MANAGED_ACCOUNT_METHOD_ID =>
            {
                RelayCredential::Codex(managed_codex::Account::open(
                    &registry, principal, account_id, false,
                )?)
            }
            // Native client grants remain owned by the official ACP/local path.
            _ => return Err(unsupported()),
        };
        Ok(match credential {
            RelayCredential::Key(key) if selected.summary.provider_id == super::opencode_go::PROVIDER => {
                use sha2::{Digest, Sha256};

                let digest = Sha256::digest(binding.relay.session.as_bytes());
                let session = format!("ses_{}", hex::encode(digest));
                RelayCredential::OpenCodeGo { key, session }
            }
            credential => credential,
        })
    })
    .await
    .map_err(|error| error.status)?;

    match credential {
        RelayCredential::AzureKey { target, key } => BoundCredential::azure_key(target, key),
        RelayCredential::Key(key) if provider == super::kuae_coding::PROVIDER => {
            BoundCredential::kuae_coding(key)
        }
        RelayCredential::Key(key) if !model_transport::xiaomi_token::accepts_key(&provider, &key) => {
            Err(StatusCode::UNAUTHORIZED)
        }
        RelayCredential::Key(key) if model_transport::xiaomi_token::region(&provider).is_some() => {
            BoundCredential::xiaomi_token(key, &provider)
        }
        RelayCredential::Key(key) if provider == super::scnet_token::PROVIDER => {
            BoundCredential::scnet_token(key)
        }
        RelayCredential::Key(key) if !super::tencent_coding::accepts_key(&provider, &key) => {
            Err(StatusCode::UNAUTHORIZED)
        }
        RelayCredential::Key(key) if provider == super::tencent_coding::PROVIDER => {
            BoundCredential::tencent_coding(key)
        }
        RelayCredential::Key(key) if let Some(base) = super::alibaba_token::base(&provider) => {
            if !super::alibaba_token::accepts_key(&provider, &key) {
                return Err(StatusCode::UNAUTHORIZED);
            }
            BoundCredential::alibaba_token(key, base)
        }
        RelayCredential::Key(key) if !super::alibaba_coding::accepts_key(&provider, &key) => {
            Err(StatusCode::UNAUTHORIZED)
        }
        RelayCredential::Key(key) if let Some(base) = super::alibaba_coding::base(&provider) => {
            BoundCredential::alibaba_coding(key, base)
        }
        RelayCredential::Key(key) if provider == super::volcengine_coding::PROVIDER => {
            BoundCredential::volcengine_coding(key)
        }
        RelayCredential::Key(key) if !super::tencent_token::accepts_key(&provider, &key) => {
            Err(StatusCode::UNAUTHORIZED)
        }
        RelayCredential::Key(key) if let Some(base) = super::tencent_token::base(&provider) => {
            BoundCredential::tencent_token(key, base)
        }
        RelayCredential::Key(key) if let Some(endpoint) = super::stepfun_plan::target(&provider) => {
            BoundCredential::stepfun_plan(key, &endpoint)
        }
        RelayCredential::Key(key) => match super::minimax_token::base(&provider) {
            Some(base) => BoundCredential::minimax_token(key, base),
            None => BoundCredential::api_key(key),
        },
        RelayCredential::BedrockKey { key, base } => BoundCredential::bedrock_key(key, base),
        RelayCredential::KimiCode { key, base } => {
            BoundCredential::kimi_code(key, base, &crate::installation::user_agent())
        }
        RelayCredential::OpenCodeGo { key, session } => BoundCredential::opencode_go(key, &session),
        RelayCredential::OpenCodeConsole { key, session } => {
            BoundCredential::opencode_console(key, &session, &crate::installation::user_agent())
        }
        RelayCredential::DigitalOcean(account) => {
            super::digitalocean_oauth::relay_credential(account).await
        }
        RelayCredential::AzureCli(cli) => cli.credential(&model).await,
        RelayCredential::VertexAdc(account) => account.credential(&model, &connection_id).await,
        RelayCredential::Snowflake(account) => account.credential().await,
        RelayCredential::SnowflakePat(credential) => Ok(credential),
        RelayCredential::ChatGpt(account) => {
            let bearer = account.access_token().await.map_err(|error| error.status)?;
            BoundCredential::chatgpt(&bearer)
        }
        #[cfg(unix)]
        RelayCredential::Copilot(account) => account.relay_credential().await,
        #[cfg(target_os = "macos")]
        RelayCredential::Codex(account) => account.relay_credential().await,
    }
}

fn uses_credential_revision(method: &str) -> bool {
    #[cfg(unix)]
    if super::copilot_device::is_method(method) {
        return true;
    }
    method == environment_key::METHOD_ID
}

enum RelayCredential {
    AzureKey { target: model_transport::credential::azure_key::AzureKeyTarget, key: String },
    BedrockKey { key: String, base: String },
    AzureCli(super::azure_entra::AzureCli),
    DigitalOcean(super::digitalocean_oauth::Account),
    VertexAdc(super::vertex_adc::Account),
    Key(String),
    KimiCode { key: String, base: &'static str },
    OpenCodeGo { key: String, session: String },
    OpenCodeConsole { key: String, session: String },
    Snowflake(super::snowflake_oauth::Account),
    SnowflakePat(model_transport::credential::BoundCredential),
    ChatGpt(super::chatgpt::Account),
    #[cfg(unix)]
    Copilot(super::copilot_device::Account),
    #[cfg(target_os = "macos")]
    Codex(managed_codex::Account),
}
