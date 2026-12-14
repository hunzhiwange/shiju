use super::*;
use agent_app_services::auth_accounts::AuthAccountScope;
use serde::Deserialize;
use serde_json::Value;
use vw_api_app_provider_profiles::agy::AgyProfile;
use vw_api_app_auth::{AuthErrorCode, AuthService};

const FIELD: &str = "managedAgyLogin";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgyBinding {
    host: String,
    principal: String,
    account_id: String,
}

impl AppProviderStore {
    pub fn agy_account_binding(
        &self,
        scope: AuthAccountScope<'_>,
        id: &str,
    ) -> Result<Option<String>, AuthErrorCode> {
        check_scope(scope)?;
        let row = self
            .agy_record(scope.tenant, id)
            .map_err(|_| AuthErrorCode::StorageUnavailable)?
            .ok_or(AuthErrorCode::NotFound)?;
        account(&row, scope)
    }
}

pub(super) fn account(
    row: &Value,
    scope: AuthAccountScope<'_>,
) -> Result<Option<String>, AuthErrorCode> {
    let Some(binding) = binding(row)? else {
        return Ok(None);
    };
    if binding.host != scope.host || binding.principal != scope.principal {
        return Err(AuthErrorCode::Forbidden);
    }
    Ok(Some(binding.account_id))
}

pub fn has_agy_binding(row: &Value) -> bool {
    row.get(FIELD).is_some()
}

pub(super) fn check_profile_edit(row: &Value, profile: &AgyProfile) -> Result<(), String> {
    if has_agy_binding(row) && (profile.api_key.is_some() || profile.base_url.is_some()) {
        return Err(
            "Agy managed binding must be removed before replacing the official profile".into()
        );
    }
    Ok(())
}

fn binding(row: &Value) -> Result<Option<AgyBinding>, AuthErrorCode> {
    row.get(FIELD)
        .map(|raw| {
            official(row)?;
            serde_json::from_value(raw.clone()).map_err(|_| AuthErrorCode::StorageUnavailable)
        })
        .transpose()
}

fn official(row: &Value) -> Result<(), AuthErrorCode> {
    let profile = super::agy::profile_from_record(row).map_err(|_| AuthErrorCode::Unsupported)?;
    if profile.api_key.is_some()
        || profile.base_url.is_some()
        || row.get("requestOptions").is_some_and(|value| !value.is_null())
    {
        return Err(AuthErrorCode::Unsupported);
    }
    Ok(())
}

fn check_scope(scope: AuthAccountScope<'_>) -> Result<(), AuthErrorCode> {
    scope.validate()?;
    if scope.service != AuthService::AgyOauth {
        return Err(AuthErrorCode::Unsupported);
    }
    Ok(())
}
