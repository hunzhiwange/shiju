use super::*;

pub(in crate::providers::live) fn validate_target(app: AppId, target: &PendingTarget) -> Result<(), WriteError> {
    if let Some(selection) = &target.omo {
        if app != AppId::OpenCode || target.project_scope.is_none() {
            return Err(WriteError::InvalidResource);
        }
        match selection {
            OmoSelection::Standard(id) | OmoSelection::Slim(id) => {
                crate::providers::validate_identity(id).map_err(|_| WriteError::InvalidResource)?;
            }
            OmoSelection::Disabled => {}
        }
    }
    if let Some(login) = &target.claude_managed_login {
        if app != AppId::Claude
            || target.kimi_binding.is_some()
            || login.principal.trim().is_empty()
            || login.principal.chars().any(char::is_control)
            || target.mode.is_none()
        {
            return Err(WriteError::InvalidResource);
        }
        crate::providers::validate_identity(&login.account_id)
            .map_err(|_| WriteError::InvalidResource)?;
    }
    if let Some(binding) = &target.kimi_binding {
        if app != AppId::Kimi
            || target.pointer.is_some()
            || target.mode.is_none()
            || binding.principal.trim().is_empty()
            || binding.principal.chars().any(char::is_control)
        {
            return Err(WriteError::InvalidResource);
        }
        crate::providers::kimi::validate_identity(&binding.provider_id)?;
        crate::providers::validate_identity(&binding.account_id)
            .map_err(|_| WriteError::InvalidResource)?;
    }
    if let Some(id) = &target.pointer {
        crate::providers::validate_identity(id).map_err(|_| WriteError::InvalidResource)?;
    }
    if serde_json::to_vec(target).map_err(|_| WriteError::InvalidResource)?.len() > 65536 {
        return Err(WriteError::InvalidResource);
    }
    Ok(())
}
pub(in crate::providers::live) fn apply_target(state: &mut AppState, tenant: &TenantScope, target: &PendingTarget) {

    if let Some(selection) = &target.omo {
        state.omo = Some(selection.clone());
    }
    if let Some(scope) = &target.project_scope {
        state.project_scope = Some(scope.clone());
    }
    if let Some(id) = &target.pointer {
        state.pointer = Some(ScopedProvider { tenant: tenant.clone(), id: id.clone() });
    }
    if let Some(login) = &target.claude_managed_login {
        state.claude_managed_login = Some(login.clone());
    }
    if let Some(binding) = &target.kimi_binding {
        state.kimi_bindings.insert(binding.provider_id.clone(), binding.clone());
    }
    if let Some(mode) = &target.mode {
        state.mode = Some(mode.clone());
        state.mode_tenant = Some(tenant.clone());
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Intent,
    Marked,
    BeforePublish,
    FilePublished,
    Published,
    Settled,
}
#[cfg(any(test, feature = "test-support"))]
type CheckpointHook = Box<dyn FnMut(&ProviderTransactions, AppId, Phase) -> Result<(), WriteError>>;
#[cfg(any(test, feature = "test-support"))]
thread_local! { pub static HOOK: std::cell::RefCell<Option<CheckpointHook>> = const { std::cell::RefCell::new(None) }; }
