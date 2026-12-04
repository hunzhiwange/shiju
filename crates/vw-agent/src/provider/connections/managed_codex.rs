//! Account-scoped Codex OAuth catalog and inference credentials.

use super::{
    ApiError, AuthAccountScope, AuthAccountStore, AuthErrorCode, AuthService, ConnectionCredential,
    MANAGED_ACCOUNT_METHOD_ID, Registry, chatgpt, managed_access_error, on_storage_thread,
    unavailable, unsupported, valid_id,
};
use app_auth_core::response::{read_body_limited, valid_token};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use model_transport::{credential::BoundCredential, quota_gate, upstream};
use serde::Deserialize;
use std::{collections::BTreeSet, time::Duration};
use vw_agent_apps::auth::{codex_refresh::CodexRefresh, credential_file::AccountCredential};
use vw_api_transport::TenantScope;

pub(in crate::provider) const API_BASE: &str = "https://chatgpt.com/backend-api/codex";
// Codex release used by the managed client and the catalog's client_version query.
pub(in crate::provider) const CLIENT_VERSION: &str = "0.171.0";

pub(in crate::provider) struct Account {
    accounts: AuthAccountStore,
    tenant: TenantScope,
    host: String,
    principal: String,
    account_id: String,
}

pub(in crate::provider) async fn catalog_account(
    tenant: TenantScope,
    directory: String,
    connection_id: String,
    revision: String,
) -> Result<Account, ApiError> {
    on_storage_thread(move || {
        let registry = chatgpt::open_registry(&tenant, &directory)?;
        let selected = registry
            .store
            .catalog_connections(&registry.owner())?
            .remove("openai")
            .flatten()
            .filter(|selected| {
                selected.summary.connection_id == connection_id
                    && selected.summary.method_id == MANAGED_ACCOUNT_METHOD_ID
                    && selected.revision == revision
            })
            .ok_or_else(|| ApiError::conflict("model connection changed or was removed"))?;
        let ConnectionCredential::Managed { principal, account_id } = selected.credential else {
            return Err(unsupported());
        };
        Account::open(&registry, principal, account_id, true)
    })
    .await
}

impl Account {
    pub(super) fn open(
        registry: &Registry,
        principal: String,
        account_id: String,
        require_ready: bool,
    ) -> Result<Self, ApiError> {
        let authorization = registry.authorize_managed(AuthService::CodexOauth)?;
        if authorization.principal != principal {
            return Err(managed_access_error(StatusCode::FORBIDDEN));
        }
        let accounts = if require_ready {
            registry.check_managed_account(&authorization, AuthService::CodexOauth, &account_id)?
        } else {
            let root = authorization.host.credential_root.as_deref().ok_or_else(unavailable)?;
            AuthAccountStore::new(registry.database.clone(), root).map_err(|_| unavailable())?
        };
        Ok(Self {
            accounts,
            tenant: registry.context.tenant.clone(),
            host: authorization.host.id,
            principal,
            account_id,
        })
    }

    pub(in crate::provider) async fn models(&self) -> Result<BTreeSet<String>, StatusCode> {
        let headers = self.headers().await?;
        let client = upstream::upstream_http_client_builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let response = super::fetch_openai_account_models(|| {
            client
                .get(format!("{API_BASE}/models"))
                .query(&[("client_version", CLIENT_VERSION)])
                .headers(headers.clone())
        })
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
        let status = response.status();
        if !status.is_success() {
            return Err(if status.is_client_error() { status } else { StatusCode::BAD_GATEWAY });
        }
        let bytes = read_body_limited(response, 1024 * 1024).await.map_err(relay_account_status)?;
        model_ids(&bytes).map_err(|_| StatusCode::BAD_GATEWAY)
    }

    pub(super) async fn relay_credential(&self) -> Result<BoundCredential, StatusCode> {
        let quota = quota_gate::Account(
            self.tenant.clone(),
            self.principal.clone(),
            self.host.clone(),
            self.account_id.clone(),
        );
        quota_gate::admit(&quota)?;
        let headers = self.headers().await?;
        let url = reqwest::Url::parse(&format!("{API_BASE}/responses"))
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
        BoundCredential::codex(url, headers, quota)
    }

    async fn headers(&self) -> Result<HeaderMap, StatusCode> {
        static ADAPTER: tokio::sync::OnceCell<CodexRefresh> = tokio::sync::OnceCell::const_new();
        let adapter = ADAPTER
            .get_or_try_init(|| async { CodexRefresh::new() })
            .await
            .map_err(relay_account_status)?;
        let scope = AuthAccountScope {
            tenant: &self.tenant,
            principal: &self.principal,
            host: &self.host,
            service: AuthService::CodexOauth,
        };
        let token = self
            .accounts
            .codex_access_token(adapter, scope, &self.account_id)
            .await
            .map_err(relay_account_status)?;
        let lease = self
            .accounts
            .managed_official_lease(scope, &self.account_id)
            .map_err(relay_account_status)?;
        let AccountCredential::CodexAuth(material) =
            lease.read().map_err(|_| relay_account_status(AuthErrorCode::StorageUnavailable))?
        else {
            return Err(StatusCode::UNAUTHORIZED);
        };
        let account = material
            .pointer("/tokens/account_id")
            .and_then(serde_json::Value::as_str)
            .ok_or(StatusCode::UNAUTHORIZED)?;
        if !valid_token(&token) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        let mut authorization = HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| StatusCode::UNAUTHORIZED)?;
        authorization.set_sensitive(true);
        let mut account = HeaderValue::from_str(account).map_err(|_| StatusCode::UNAUTHORIZED)?;
        account.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(header::AUTHORIZATION, authorization);
        headers.insert("chatgpt-account-id", account);
        headers.insert("originator", HeaderValue::from_static("codex_cli_rs"));
        headers.insert("version", HeaderValue::from_static(CLIENT_VERSION));
        Ok(headers)
    }
}

fn model_ids(bytes: &[u8]) -> Result<BTreeSet<String>, serde_json::Error> {
    #[derive(Deserialize)]
    struct Catalog {
        models: Vec<Model>,
    }
    #[derive(Deserialize)]
    struct Model {
        slug: String,
        visibility: String,
    }

    let catalog: Catalog = serde_json::from_slice(bytes)?;
    // `supported_in_api` applies to API-key clients. This endpoint uses Codex OAuth.
    Ok(catalog
        .models
        .into_iter()
        .filter(|model| model.visibility == "list" && valid_id(&model.slug))
        .map(|model| model.slug)
        .collect())
}

fn relay_account_status(error: AuthErrorCode) -> StatusCode {
    match error {
        AuthErrorCode::Unauthenticated | AuthErrorCode::ReauthRequired => StatusCode::UNAUTHORIZED,
        AuthErrorCode::Forbidden
        | AuthErrorCode::IdentityMismatch
        | AuthErrorCode::AuthorizationDenied => StatusCode::FORBIDDEN,
        AuthErrorCode::NotFound => StatusCode::GONE,
        AuthErrorCode::Unsupported | AuthErrorCode::ExecutionChannelUnavailable => {
            StatusCode::NOT_IMPLEMENTED
        }
        AuthErrorCode::UpstreamFailure => StatusCode::BAD_GATEWAY,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    }
}

#[cfg(test)]
#[path = "managed_codex_tests.rs"]
mod tests;
