use agent_app_services::auth_accounts::{AuthAccountScope, AuthAccountStore};
use agent_app_services::auth_host::AuthAccountHost;
use agent_database::GlobalDatabase;
use vw_agent_apps::{
    auth::{
        agy_account::{AgyNativeTarget, require_account as require_agy_account},
        kimi_account::KimiNativeTarget,
    },
    providers::live::commit::{ExecutionHostId, ProviderTransactions},
};
use vw_api_app_auth::{AuthErrorCode, AuthService};
use {crate::AppProviderStore, std::sync::Arc, vw_api_app_identity::AppId};
fn require_binding_account(
    accounts: &AuthAccountStore,
    host: &AuthAccountHost,
    scope: AuthAccountScope<'_>,
    id: &str,
) -> Result<(), AuthErrorCode> {
    match scope.service {
        AuthService::AgyOauth => require_agy_account(
            scope,
            AgyNativeTarget { home: &host.home, exclusive_owner: Some(scope) },
            id,
        ),
        AuthService::DshAccount => Err(AuthErrorCode::Unsupported),
        _ => accounts.read_metadata(&scope, id).map(|_| ()),
    }
}

fn native_transactions(
    host: &AuthAccountHost,
) -> Result<Option<Arc<ProviderTransactions>>, AuthErrorCode> {
    let id = ExecutionHostId::new(&host.id).map_err(|_| AuthErrorCode::StorageUnavailable)?;
    ProviderTransactions::open_existing(&host.credential_root, id)
        .map(|transactions| transactions.map(Arc::new))
        .map_err(|_| AuthErrorCode::StorageUnavailable)
}

pub fn require_provider_account(
    database: GlobalDatabase,
    host: &AuthAccountHost,
    scope: AuthAccountScope<'_>,
    app: AppId,
    provider: &str,
    account: &str,
) -> Result<(), AuthErrorCode> {
    let providers =
        AppProviderStore::new(database.clone()).map_err(|_| AuthErrorCode::StorageUnavailable)?;
    let transactions = if app == AppId::Kimi {
        Some(native_transactions(host)?.ok_or(AuthErrorCode::NotFound)?)
    } else {
        None
    };
    let bound = provider_binding(&providers, host, scope, app, provider, transactions.as_ref())?;
    if bound.as_deref() != Some(account) {
        return Err(AuthErrorCode::NotFound);
    }
    let accounts = AuthAccountStore::new(database, &host.credential_root)
        .map_err(|_| AuthErrorCode::StorageUnavailable)?;
    require_binding_account(&accounts, host, scope, account)
}

fn provider_binding(
    providers: &AppProviderStore,
    host: &AuthAccountHost,
    scope: AuthAccountScope<'_>,
    app: AppId,
    provider: &str,
    transactions: Option<&Arc<ProviderTransactions>>,
) -> Result<Option<String>, AuthErrorCode> {
    match app {
        AppId::Codex => providers.codex_account_binding(scope, provider),
        AppId::Claude => providers.claude_account_binding(scope, provider),
        AppId::Agy => providers.agy_account_binding(scope, provider),
        AppId::Kimi => providers.kimi_account_binding(
            scope,
            &host.credential_root,
            &KimiNativeTarget {
                home: &host.home,
                transactions: transactions.ok_or(AuthErrorCode::Unsupported)?,
                provider_id: provider,
            },
        ),
        _ => Err(AuthErrorCode::Unsupported),
    }
}
