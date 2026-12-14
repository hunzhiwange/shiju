use super::AppProviderStore;
use agent_app_services::auth_accounts::AuthAccountScope;
use serde_json::Value;
use vw_agent_apps::providers::live::commit::ClaudeManagedLogin;
use vw_api_app_provider_base::claude::ClaudeConfig;
use vw_api_app_provider_base::claude::ClaudeProfile;
use vw_api_app_auth::{AuthErrorCode, AuthService};

const FIELD: &str = "managedClaudeLogin";

impl AppProviderStore {
    pub fn claude_account_binding(
        &self,
        scope: AuthAccountScope<'_>,
        provider_id: &str,
    ) -> Result<Option<String>, AuthErrorCode> {
        check_scope(scope)?;
        let row = self
            .claude_record(scope.tenant, provider_id)
            .map_err(|_| AuthErrorCode::StorageUnavailable)?
            .ok_or(AuthErrorCode::NotFound)?;
        Ok(scoped_binding(&row, scope)?.map(|binding| binding.account_id))
    }
}

pub fn managed_claude_binding(
    row: &Value,
) -> Result<Option<ClaudeManagedLogin>, AuthErrorCode> {
    row.get(FIELD)
        .map(|raw| {
            official(row)?;
            serde_json::from_value(raw.clone()).map_err(|_| AuthErrorCode::StorageUnavailable)
        })
        .transpose()
}

fn scoped_binding(
    row: &Value,
    scope: AuthAccountScope<'_>,
) -> Result<Option<ClaudeManagedLogin>, AuthErrorCode> {
    let binding = managed_claude_binding(row)?;
    if binding.as_ref().is_some_and(|binding| !same_scope(binding, scope)) {
        return Err(AuthErrorCode::Forbidden);
    }
    Ok(binding)
}

pub fn same_scope(binding: &ClaudeManagedLogin, scope: AuthAccountScope<'_>) -> bool {
    &binding.tenant == scope.tenant
        && binding.host == scope.host
        && binding.principal == scope.principal
}

fn official(row: &Value) -> Result<(), AuthErrorCode> {
    let profile: ClaudeProfile =
        serde_json::from_value(row.get("claude").cloned().ok_or(AuthErrorCode::Unsupported)?)
            .map_err(|_| AuthErrorCode::StorageUnavailable)?;
    if !matches!(profile.config, ClaudeConfig::Official { account: None })
        || row.pointer("/meta/authBinding").is_some()
        || row.pointer("/meta/claudeAccountId").is_some()
    {
        return Err(AuthErrorCode::Unsupported);
    }
    Ok(())
}

fn check_scope(scope: AuthAccountScope<'_>) -> Result<(), AuthErrorCode> {
    scope.validate()?;
    if scope.service != AuthService::ClaudeOfficial {
        return Err(AuthErrorCode::Unsupported);
    }
    Ok(())
}

pub(super) fn preserve_managed_binding(
    stored: Option<&Value>,
    profile: &ClaudeProfile,
    row: &mut Value,
) -> Result<(), String> {
    if let Some(reference) = stored.and_then(|row| row.get(FIELD)) {
        if !matches!(profile.config, ClaudeConfig::Official { account: None }) {
            return Err(
                "Claude managed binding must be removed before replacing the official profile"
                    .into(),
            );
        }
        row[FIELD] = reference.clone();
    }
    Ok(())
}
