use super::AppProviderStore;
use agent_app_services::auth_accounts::{AuthAccountScope, AuthAccountStore};
use agent_database::run_sync_database;
use serde_json::Value;
use std::path::Path;
use vw_agent_apps::auth::kimi_account::KimiNativeTarget;
use {
    vw_api_app_auth::AuthErrorCode,
    vw_api_app_auth::AuthService,
    vw_api_transport::id::TenantScope,
};

impl AppProviderStore {
    pub fn kimi_account_binding(
        &self,
        scope: AuthAccountScope<'_>,
        credential_root: &Path,
        native: &KimiNativeTarget<'_>,
    ) -> Result<Option<String>, AuthErrorCode> {
        native.check_scope(scope)?;
        let row = binding_row(self, scope, native.provider_id)?;
        let Some(id) = native.bound_account(scope, connection(&row)?)? else {
            return Ok(None);
        };
        let accounts = self.binding_accounts(credential_root)?;
        run_sync_database(|| Ok(accounts.read_metadata(&scope, &id)))
            .map_err(|_| AuthErrorCode::StorageUnavailable)??;
        Ok(Some(id))
    }

    fn binding_accounts(&self, root: &Path) -> Result<AuthAccountStore, AuthErrorCode> {
        run_sync_database(|| {
            AuthAccountStore::new(self.database.clone(), root).map_err(anyhow::Error::msg)
        })
        .map_err(|_| AuthErrorCode::StorageUnavailable)
    }
}

fn binding_row(
    store: &AppProviderStore,
    scope: AuthAccountScope<'_>,
    id: &str,
) -> Result<Value, AuthErrorCode> {
    scope.validate()?;
    if scope.service != AuthService::KimiOauth {
        return Err(AuthErrorCode::Unsupported);
    }
    vw_agent_apps::providers::kimi::validate_identity(id)
        .map_err(|_| AuthErrorCode::InvalidInput)?;
    let tenant: &TenantScope = scope.tenant;
    run_sync_database(|| store.kimi_record(tenant, id).map_err(anyhow::Error::msg))
        .map_err(|_| AuthErrorCode::StorageUnavailable)?
        .ok_or(AuthErrorCode::NotFound)
}

fn connection(row: &Value) -> Result<&Value, AuthErrorCode> {
    use vw_agent_apps::providers::kimi::{form::managed, official};
    let connection = row
        .pointer("/kimi/declaration/provider")
        .filter(|node| official(node))
        .ok_or(AuthErrorCode::Unsupported)?;
    if managed(row) || row.pointer("/settingsConfig/provider") != Some(connection) {
        return Err(AuthErrorCode::Unsupported);
    }
    Ok(connection)
}
