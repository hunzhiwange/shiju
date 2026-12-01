//! Account-scoped Snowflake Cortex PAT and pasted bearer tokens.

use super::{
    ApiError, ConnectionCredential, HostFuture, Method, ProviderConnectRequest,
    ProviderConnectResult, ProviderConnectionKind, Registry, StatusCode, invalid_input,
    on_storage_thread, snowflake_oauth,
};
use crate::provider::model_catalog::AuthorizedModels;
use gateway_provider::{ApiKeyTarget, SelectedConnection};
use model_transport::credential::BoundCredential;
use reqwest::Url;
use serde::Deserialize;

pub(crate) const METHOD_ID: &str = "snowflake-pat";
pub(in crate::provider) const PROVIDER: &str = "snowflake-cortex";
const ADAPTER: &str = "openai-compatible";

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "Snowflake Cortex PAT or bearer token",
    kind: ProviderConnectionKind::ApiKey,
    trusted_login_hosts: &[],
    fields: &[
        ("account", "Snowflake account (org-account)", false),
        ("key", "Snowflake PAT or bearer token", true),
    ],
    capabilities: &["Limited to the specified Snowflake account and the token's Cortex role"],
    available: |_| vec![PROVIDER.into()],
    connect,
    flow: None,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    account: String,
    key: String,
}

fn connect(
    registry: Registry,
    request: ProviderConnectRequest,
    select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(async move {
        if request.provider_id != PROVIDER {
            return Err(super::unsupported());
        }
        let input: Input = serde_json::from_value(request.input).map_err(|_| invalid_input())?;
        let account = account(&input.account)?;
        let key = input.key.trim();
        if !snowflake_oauth::valid_secret(key) {
            return Err(invalid_input());
        }

        // Verify Cortex access under the role encoded by Snowflake before saving the token.
        discover(&account, key).await?;
        let key = key.to_owned();
        let target = ApiKeyTarget { url: base(&account), adapter: ADAPTER.into() };
        on_storage_thread(move || {
            let connection = registry.store.save_api_key_for_target(
                &registry.owner(),
                PROVIDER,
                METHOD_ID,
                &key,
                Some(target),
                select,
            )?;
            Ok(ProviderConnectResult::Connected { connection })
        })
        .await
    })
}

fn account(value: &str) -> Result<String, ApiError> {
    let input = value.trim().to_ascii_lowercase();
    if let Some(host) = input.strip_prefix("https://")
        && !host.trim_end_matches('/').ends_with(".snowflakecomputing.com")
    {
        return Err(invalid_input());
    }
    snowflake_oauth::account(&input)
}

fn base(account: &str) -> String {
    format!("https://{account}.snowflakecomputing.com/api/v2/cortex/v1")
}

pub(in crate::provider) fn binding(
    selection: &SelectedConnection,
) -> Result<(String, &str), ApiError> {
    let ConnectionCredential::ApiKey { encrypted, target: Some(target) } = &selection.credential
    else {
        return Err(super::unsupported());
    };
    if selection.summary.provider_id != PROVIDER
        || selection.summary.method_id != METHOD_ID
        || target.adapter != ADAPTER
    {
        return Err(super::unsupported());
    }
    let url = Url::parse(&target.url).map_err(|_| invalid_input())?;
    let host = url.host_str().ok_or_else(invalid_input)?;
    let account = snowflake_oauth::account(host)?;
    if target.url != base(&account) {
        return Err(ApiError::conflict("Snowflake account endpoint changed"));
    }
    Ok((account, encrypted))
}

pub(in crate::provider) async fn discover(
    account: &str,
    key: &str,
) -> Result<AuthorizedModels, ApiError> {
    snowflake_oauth::discover_models(account, key, false).await.map_err(|mut error| {
        error.message = match error.status {
            StatusCode::UNAUTHORIZED => "Snowflake token is invalid or expired".into(),
            StatusCode::FORBIDDEN => "Snowflake account or role lacks Cortex access".into(),
            _ => error.message,
        };
        error
    })
}

pub(super) fn credential(
    registry: &Registry,
    selection: &SelectedConnection,
) -> Result<BoundCredential, ApiError> {
    let (account, encrypted) = binding(selection)?;
    let key = registry.store.open_api_key(encrypted)?;
    let endpoint = snowflake_oauth::cortex_endpoint(&account)?;
    BoundCredential::snowflake_bearer(key, &endpoint)
        .map_err(|status| ApiError { status, message: "Snowflake token could not be used".into() })
}
