use super::*;
use agent_app_services::auth_accounts::AuthAccountScope;
use serde::Deserialize;
use serde_json::Value;
use vw_api_app_auth::{AuthErrorCode, AuthService};

use vw_agent_apps::providers::codex_catalog::form::official_binding_model;

const FIELD: &str = "managedCodexLogin";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodexBinding {
    host: String,
    principal: String,
    account_id: String,
}

impl AppProviderStore {
    pub fn codex_account_binding(
        &self,
        scope: AuthAccountScope<'_>,
        id: &str,
    ) -> Result<Option<String>, AuthErrorCode> {
        check_scope(scope)?;
        let row = self
            .codex_record(scope.tenant, id)
            .map_err(|_| AuthErrorCode::StorageUnavailable)?
            .ok_or(AuthErrorCode::NotFound)?;
        Ok(account(&row, scope)?.map(|(id, _)| id))
    }
}

pub(super) fn account(
    row: &Value,
    scope: AuthAccountScope<'_>,
) -> Result<Option<(String, Option<String>)>, AuthErrorCode> {
    let Some(binding) = binding(row)? else {
        return Ok(None);
    };
    if binding.host != scope.host || binding.principal != scope.principal {
        return Err(AuthErrorCode::Forbidden);
    }
    Ok(Some((binding.account_id, official_binding_model(row)?)))
}

pub(super) fn saved_reference(row: &Value) -> Option<&Value> {
    row.get(FIELD)
}

pub(super) fn preserve_reference(reference: Option<Value>, row: &mut Value) -> Result<(), String> {
    if let Some(reference) = reference {
        official_binding_model(row).map_err(
            |_| "Codex managed binding must be removed before replacing the official profile",
        )?;
        row[FIELD] = reference;
    }
    Ok(())
}

pub fn has_codex_binding(row: &Value) -> bool {
    row.get(FIELD).is_some()
}

fn binding(row: &Value) -> Result<Option<CodexBinding>, AuthErrorCode> {
    row.get(FIELD)
        .map(|raw| {
            serde_json::from_value(raw.clone()).map_err(|_| AuthErrorCode::StorageUnavailable)
        })
        .transpose()
}

fn check_scope(scope: AuthAccountScope<'_>) -> Result<(), AuthErrorCode> {
    scope.validate()?;
    if scope.service != AuthService::CodexOauth {
        return Err(AuthErrorCode::Unsupported);
    }
    Ok(())
}
