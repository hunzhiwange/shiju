use super::*;
use crate::providers::live::commit::{AppState, KimiBinding};

impl KimiNativeTarget<'_> {
    pub fn bound_account(
        &self,
        scope: AuthAccountScope<'_>,
        catalog_connection: &Value,
    ) -> Result<Option<String>, AuthErrorCode> {
        self.check_scope(scope)?;
        if self.transactions.pending(AppId::Kimi).map_err(write_error)?.is_some() {
            return Err(AuthErrorCode::Conflict);
        }
        let state = self.transactions.state(AppId::Kimi).map_err(write_error)?;
        let Some(binding) = self.binding(&state, scope.tenant, scope.principal)? else {
            return Ok(None);
        };
        let config = kimi::read(self.home).map_err(write_error)?.ok_or(AuthErrorCode::NotFound)?;
        check_catalog(&config, self.provider_id, catalog_connection)?;
        let slot = oauth_slot(catalog_connection, binding.region)?;
        if slot != binding.slot
            || self.transactions.state(AppId::Kimi).map_err(write_error)? != state
            || self.transactions.pending(AppId::Kimi).map_err(write_error)?.is_some()
        {
            return Err(AuthErrorCode::Conflict);
        }
        Ok(Some(binding.account_id.clone()))
    }

    pub fn check_scope(&self, scope: AuthAccountScope<'_>) -> Result<(), AuthErrorCode> {
        scope.validate()?;
        if scope.service != AuthService::KimiOauth
            || std::env::var_os("KIMI_DISABLE_OAUTH_LOCK").as_deref() == Some("1".as_ref())
        {
            return Err(AuthErrorCode::Unsupported);
        }
        if &ExecutionHostId::new(scope.host).map_err(write_error)?
            != self.transactions.execution_host()
        {
            return Err(AuthErrorCode::Forbidden);
        }
        kimi::validate_identity(self.provider_id).map_err(write_error)
    }

    pub(super) fn binding<'a>(
        &self,
        state: &'a AppState,
        tenant: &vw_api_transport::TenantScope,
        principal: &str,
    ) -> Result<Option<&'a KimiBinding>, AuthErrorCode> {
        let binding = state.kimi_bindings.get(self.provider_id);
        if binding.is_some_and(|b| {
            state.mode_tenant.as_ref() != Some(tenant)
                || b.principal != principal
                || b.provider_id != self.provider_id
        }) {
            return Err(AuthErrorCode::Forbidden);
        }
        Ok(binding)
    }
}

pub(super) fn check_catalog(
    config: &[u8],
    id: &str,
    catalog_connection: &Value,
) -> Result<(), AuthErrorCode> {
    let profiles = kimi::declarations(Some(config)).map_err(write_error)?;
    let native = profiles.get(id).ok_or(AuthErrorCode::NotFound)?;
    let models = native.declaration["models"].as_object().ok_or(AuthErrorCode::InvalidInput)?;
    if models.is_empty() {
        return Err(AuthErrorCode::NotFound);
    }
    if &native.declaration["provider"] != catalog_connection {
        return Err(AuthErrorCode::Conflict);
    }
    Ok(())
}

pub(super) fn lease_error(error: String) -> AuthErrorCode {
    if error == "official account is in use" {
        AuthErrorCode::AccountInUse
    } else {
        AuthErrorCode::StorageUnavailable
    }
}
