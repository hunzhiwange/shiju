use super::{AuthAccountScope, AuthAccountStore, AuthErrorCode, AuthService};

const MANAGED_DEFAULT_NAMESPACE: &str = "agent_apps.auth_defaults.v2";

impl AuthAccountStore {
    pub fn managed_default_account(
        &self,
        scope: AuthAccountScope<'_>,
    ) -> Result<Option<String>, AuthErrorCode> {
        scope.validate()?;
        if !matches!(
            scope.service,
            AuthService::GithubCopilot | AuthService::CodexOauth | AuthService::XaiOauth
        ) {
            return Err(AuthErrorCode::Unsupported);
        }
        let key = serde_json::to_string(&(scope.principal, scope.host, scope.service))
            .map_err(|_| AuthErrorCode::InvalidInput)?;
        self.metadata
            .get(scope.tenant, MANAGED_DEFAULT_NAMESPACE, &key)
            .map_err(|_| AuthErrorCode::StorageUnavailable)?
            .map(|payload| {
                let id: String = serde_json::from_str(&payload)
                    .map_err(|_| AuthErrorCode::StorageUnavailable)?;
                vw_agent_apps::providers::validate_identity(&id)
                    .map_err(|_| AuthErrorCode::StorageUnavailable)?;
                Ok(id)
            })
            .transpose()
    }
}
