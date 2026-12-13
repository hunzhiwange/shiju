use app_settings_store::settings_store::GatewaySettingsStore;
use agent_database::GlobalDatabase;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
pub use vw_agent_apps::auth::flow::AuthAccountScope;
#[cfg(not(target_arch = "wasm32"))]
use vw_agent_apps::auth::{
    codex_refresh::CodexRefresh,
    copilot::{CopilotAuth, CopilotDeviceStart},
    copilot_token::CopilotSession,
    flow::AuthFlows,
    xai_refresh::XaiRefresh,
};
use vw_agent_apps::{
    apps::launch::{
        account::{AccountLaunch, prepare_account_launch},
        request::validate_launch_request,
    },
    auth::{
        credential_file::{AccountCredential, CredentialFileStore},
        credential_lease::CredentialLease,
    },
};
#[cfg(not(target_arch = "wasm32"))]
use vw_api_app_auth::{AuthAccount, AuthFlow, AuthService};
use {
    vw_api_transport::TimestampMs,
    vw_api_app_identity::AppId,
    vw_api_app_identity::AppInstallation,
    vw_api_app_identity::LaunchRequest,
    vw_api_app_auth::AuthErrorCode,
    vw_api_app_auth::AuthRegion,
    vw_api_transport::id::TenantScope,
};

#[cfg(not(target_arch = "wasm32"))]
mod defaults;
#[cfg(not(target_arch = "wasm32"))]
mod read;
const MANAGED_ACCOUNT_NAMESPACE: &str = "agent_apps.auth_accounts.v2";

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthAccountMetadata {
    pub external_identity_sha256: [u8; 32],
    pub authenticated_at: TimestampMs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<AuthRegion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl AuthAccountMetadata {
    pub fn new(
        external_identity: &str,
        authenticated_at: TimestampMs,
    ) -> Result<Self, AuthErrorCode> {
        if external_identity.trim().is_empty() || external_identity.chars().any(char::is_control) {
            return Err(AuthErrorCode::InvalidInput);
        }
        Ok(Self {
            external_identity_sha256: Sha256::digest(external_identity).into(),
            authenticated_at,
            github_domain: None,
            region: None,
            label: None,
        })
    }
}

pub struct AuthAccountStore {
    metadata: GatewaySettingsStore,
    credentials: CredentialFileStore,
}
pub struct AuthAccountLaunch {
    launch: AccountLaunch,
    lease: CredentialLease,
}
impl AuthAccountLaunch {
    pub fn run(self) -> Result<(), String> {
        self.run_with(|command| {
            command
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
        })
    }
    pub fn run_with(
        self,
        execute: impl FnOnce(&mut std::process::Command) -> std::io::Result<std::process::ExitStatus>,
    ) -> Result<(), String> {
        let Self { launch, lease } = self;
        let result = launch.run_with_lease_using(&lease, execute);
        drop(lease);
        result
    }
}
impl AuthAccountStore {
    pub fn new(database: GlobalDatabase, credential_root: &Path) -> Result<Self, String> {
        Ok(Self {
            metadata: GatewaySettingsStore::new(database)
                .map_err(|_| "official account metadata unavailable")?,
            credentials: CredentialFileStore::new(credential_root)?,
        })
    }

    #[cfg(windows)]
    pub fn new_chatgpt(database: GlobalDatabase, credential_root: &Path) -> Result<Self, String> {
        Ok(Self {
            metadata: GatewaySettingsStore::new(database)
                .map_err(|_| "official account metadata unavailable")?,
            credentials: CredentialFileStore::new_chatgpt(credential_root)?,
        })
    }
    pub fn chatgpt_lease(
        &self,
        scope: AuthAccountScope<'_>,
        id: &str,
        create: bool,
    ) -> Result<CredentialLease, AuthErrorCode> {
        self.credentials.lease_chatgpt(scope, id, create).map_err(|error| {
            if error == "official account is in use" {
                AuthErrorCode::Conflict
            } else {
                AuthErrorCode::StorageUnavailable
            }
        })
    }

    pub fn insert_metadata(
        &self,
        scope: &AuthAccountScope<'_>,
        account_id: &str,
        metadata: &AuthAccountMetadata,
    ) -> Result<(), AuthErrorCode> {
        let key = Self::managed_key(scope, account_id)?;
        let payload =
            serde_json::to_string(metadata).map_err(|_| AuthErrorCode::StorageUnavailable)?;
        let inserted = self
            .metadata
            .insert_if_absent(scope.tenant, MANAGED_ACCOUNT_NAMESPACE, &key, &payload)
            .map_err(|_| AuthErrorCode::StorageUnavailable)?;
        if !inserted {
            return Err(AuthErrorCode::Conflict);
        }
        Ok(())
    }

    pub fn read_metadata(
        &self,
        scope: &AuthAccountScope<'_>,
        account_id: &str,
    ) -> Result<AuthAccountMetadata, AuthErrorCode> {
        let key = Self::managed_key(scope, account_id)?;
        let payload = self
            .metadata
            .get(scope.tenant, MANAGED_ACCOUNT_NAMESPACE, &key)
            .map_err(|_| AuthErrorCode::StorageUnavailable)?
            .ok_or(AuthErrorCode::NotFound)?;
        serde_json::from_str(&payload).map_err(|_| AuthErrorCode::StorageUnavailable)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub async fn copilot_session(
        &self,
        adapter: &CopilotAuth,
        scope: AuthAccountScope<'_>,
        account_id: &str,
    ) -> Result<CopilotSession, AuthErrorCode> {
        if scope.service != AuthService::GithubCopilot {
            return Err(AuthErrorCode::Unsupported);
        }
        let metadata =
            agent_database::run_sync_database(
                || Ok(self.read_metadata(&scope, account_id)),
            )
            .map_err(|_| AuthErrorCode::StorageUnavailable)??;
        let authority = metadata.github_domain.ok_or(AuthErrorCode::StorageUnavailable)?;
        adapter.session(&self.credentials, scope, account_id, &authority).await
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn copilot_diagnostic_generation(
        &self,
        scope: &AuthAccountScope<'_>,
        account_id: &str,
    ) -> Result<(AuthAccountMetadata, [u8; 32]), AuthErrorCode> {
        self.read_metadata(scope, account_id)?;
        let lease = self
            .credentials
            .lease_copilot(*scope, account_id, false)
            .map_err(|_| AuthErrorCode::StorageUnavailable)?;
        let metadata = self.read_metadata(scope, account_id)?;
        let AccountCredential::CopilotToken(token) =
            lease.read().map_err(|_| AuthErrorCode::StorageUnavailable)?
        else {
            return Err(AuthErrorCode::ReauthRequired);
        };
        Ok((metadata, Sha256::digest(token.as_bytes()).into()))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub async fn codex_access_token(
        &self,
        adapter: &CodexRefresh,
        scope: AuthAccountScope<'_>,
        account_id: &str,
    ) -> Result<String, AuthErrorCode> {
        if scope.service != AuthService::CodexOauth {
            return Err(AuthErrorCode::Unsupported);
        }
        agent_database::run_sync_database(|| Ok(self.read_metadata(&scope, account_id)))
            .map_err(|_| AuthErrorCode::StorageUnavailable)??;
        adapter.access_token(&self.credentials, scope, account_id).await
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub async fn xai_access_token(
        &self,
        adapter: &XaiRefresh,
        scope: AuthAccountScope<'_>,
        account_id: &str,
    ) -> Result<String, AuthErrorCode> {
        if scope.service != AuthService::XaiOauth {
            return Err(AuthErrorCode::Unsupported);
        }
        agent_database::run_sync_database(|| Ok(self.read_metadata(&scope, account_id)))
            .map_err(|_| AuthErrorCode::StorageUnavailable)??;
        adapter.access_token(&self.credentials, scope, account_id).await
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub async fn poll_copilot(
        &self,
        adapter: &CopilotAuth,
        flows: &AuthFlows,
        scope: AuthAccountScope<'_>,
        started: &CopilotDeviceStart,
    ) -> Result<AuthFlow, AuthErrorCode> {
        adapter
            .poll(flows, scope, started, |bound, account, identity, token| {
                self.commit_copilot(bound, account, identity, token)
            })
            .await
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn commit_copilot(
        &self,
        scope: AuthAccountScope<'_>,
        account: &AuthAccount,
        identity: &str,
        token: &str,
    ) -> Result<(), AuthErrorCode> {
        agent_database::run_sync_database(|| {
            Ok(self.store_copilot(scope, account, identity, token))
        })
        .map_err(|_| AuthErrorCode::StorageUnavailable)?
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn store_copilot(
        &self,
        scope: AuthAccountScope<'_>,
        account: &AuthAccount,
        identity: &str,
        token: &str,
    ) -> Result<(), AuthErrorCode> {
        let authenticated_at = account.authenticated_at.ok_or(AuthErrorCode::InvalidInput)?;
        let mut metadata = AuthAccountMetadata::new(identity, authenticated_at)?;
        metadata.github_domain =
            Some(account.github_domain.clone().ok_or(AuthErrorCode::InvalidInput)?);
        metadata.label = Some(account.label.clone());
        let id = &account.account_id;
        let lease = self
            .credentials
            .lease_copilot(scope, id, true)
            .map_err(|_| AuthErrorCode::StorageUnavailable)?;
        let existing = match self.read_metadata(&scope, id) {
            Ok(saved) if saved.external_identity_sha256 == metadata.external_identity_sha256 => {
                true
            }
            Ok(_) => return Err(AuthErrorCode::IdentityMismatch),
            Err(AuthErrorCode::NotFound) => false,
            Err(error) => return Err(error),
        };

        let credential = AccountCredential::CopilotToken(token.to_owned());
        if existing {
            lease.save(&credential).map_err(|_| AuthErrorCode::StorageUnavailable)
        } else {
            self.publish_oauth_credential(&scope, id, &metadata, &lease, &credential)
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn publish_oauth_credential(
        &self,
        scope: &AuthAccountScope<'_>,
        id: &str,
        metadata: &AuthAccountMetadata,
        lease: &CredentialLease,
        credential: &AccountCredential,
    ) -> Result<(), AuthErrorCode> {
        lease.save(credential).map_err(|_| AuthErrorCode::StorageUnavailable)?;
        if let Err(error) = self.insert_metadata(scope, id, metadata) {
            match self.read_metadata(scope, id) {
                Ok(saved) if saved == *metadata => return Ok(()),
                Ok(_) | Err(AuthErrorCode::NotFound) => lease
                    .remove_unpublished_oauth()
                    .map_err(|_| AuthErrorCode::StorageUnavailable)?,
                Err(_) => {
                }
            }
            return Err(error);
        }
        Ok(())
    }

    pub fn managed_key(
        scope: &AuthAccountScope<'_>,
        account_id: &str,
    ) -> Result<String, AuthErrorCode> {
        scope.validate()?;
        vw_agent_apps::providers::validate_identity(account_id)
            .map_err(|_| AuthErrorCode::InvalidInput)?;
        serde_json::to_string(&(scope.principal, scope.host, scope.service, account_id))
            .map_err(|_| AuthErrorCode::InvalidInput)
    }

    fn key(host: &str, app: AppId, account_id: &str) -> Result<String, String> {
        for value in [host, account_id] {
            vw_agent_apps::providers::validate_identity(value)
                .map_err(|_| "invalid official account identity")?;
        }
        serde_json::to_string(&(host, app, account_id))
            .map_err(|_| "invalid official account identity".into())
    }
    pub fn list(
        &self,
        tenant: &TenantScope,
        host: &str,
        app: AppId,
    ) -> Result<Vec<String>, String> {
        if !matches!(app, AppId::Claude | AppId::Codex) {
            return Ok(vec![]);
        }
        let mut ids = Vec::new();
        for entry in self
            .metadata
            .list(tenant, "agent_apps.auth_accounts")
            .map_err(|_| "official account metadata unavailable")?
        {
            let (record_host, record_app, id): (String, AppId, String) =
                serde_json::from_str(&entry.config_key)
                    .map_err(|_| "invalid stored official account metadata")?;
            if record_host == host
                && record_app == app
                && entry.payload_json == "{\"configured\":true}"
            {
                Self::key(host, app, &id)?;
                if self.credentials.read(tenant, host, app, &id).is_ok() {
                    ids.push(id);
                }
            }
        }
        ids.sort();
        Ok(ids)
    }
    pub fn save(
        &self,
        tenant: &TenantScope,
        host: &str,
        app: AppId,
        account_id: &str,
        credential: &AccountCredential,
    ) -> Result<(), String> {
        let key = Self::key(host, app, account_id)?;
        self.credentials.validate_material_scope(tenant, host, app, account_id, credential)?;
        let lease = self.credentials.lease(tenant, host, app, account_id, true)?;
        self.metadata
            .upsert(tenant, "agent_apps.auth_accounts", &key, "{\"configured\":true}")
            .map_err(|_| "official account metadata unavailable")?;
        lease.save(credential)
    }
    pub fn register_claude_directory(
        &self,
        tenant: &TenantScope,
        host: &str,
        account_id: &str,
    ) -> Result<(), String> {
        let key = Self::key(host, AppId::Claude, account_id)?;
        self.credentials.register_claude_directory(tenant, host, account_id)?;
        self.metadata
            .upsert(tenant, "agent_apps.auth_accounts", &key, "{\"configured\":true}")
            .map_err(|_| "official account metadata unavailable")?;
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_launch(
        &self,
        tenant: &TenantScope,
        host: &str,
        account_id: &str,
        request: &LaunchRequest,
        installations: &[AppInstallation],
        roots: &[PathBuf],
        private_temp_root: &Path,
    ) -> Result<AuthAccountLaunch, String> {
        let key = Self::key(host, request.app_id, account_id)?;
        if self
            .metadata
            .get(tenant, "agent_apps.auth_accounts", &key)
            .map_err(|_| "official account metadata unavailable")?
            .as_deref()
            != Some("{\"configured\":true}")
        {
            return Err("official account not found".into());
        }
        let material = validate_launch_request(request, host, installations, roots, false)?;
        let lease = self.credentials.lease(tenant, host, request.app_id, account_id, false)?;
        let credential = lease.read()?;
        let launch =
            prepare_account_launch(request.app_id, credential, material, private_temp_root)?;
        Ok(AuthAccountLaunch { launch, lease })
    }
}
#[cfg(test)]
#[path = "auth_accounts_tests.rs"]
mod tests;

#[cfg(unix)]
impl AuthAccountStore {
    pub fn managed_official_lease(
        &self,
        scope: AuthAccountScope<'_>,
        id: &str,
    ) -> Result<CredentialLease, AuthErrorCode> {
        let app = match scope.service {
            AuthService::ClaudeOfficial => AppId::Claude,
            AuthService::CodexOauth => AppId::Codex,
            _ => return Err(AuthErrorCode::Unsupported),
        };
        self.read_metadata(&scope, id)?;
        let lease = self
            .credentials
            .for_owner(scope.principal)
            .and_then(|owner| owner.lease(scope.tenant, scope.host, app, id, false))
            .map_err(|error| {
                if error == "official account is in use" {
                    AuthErrorCode::AccountInUse
                } else {
                    AuthErrorCode::StorageUnavailable
                }
            })?;
        self.read_metadata(&scope, id)?;
        Ok(lease)
    }
}

#[cfg(target_os = "macos")]
impl AuthAccountStore {
    pub fn claude_managed_directory(
        &self,
        lease: &CredentialLease,
    ) -> Result<vw_agent_apps::auth::credential_file::ClaudeAccountDirectory, AuthErrorCode> {
        match lease.read().map_err(|_| AuthErrorCode::StorageUnavailable)? {
            AccountCredential::ClaudeDirectory(directory) => Ok(directory),
            _ => Err(AuthErrorCode::ReauthRequired),
        }
    }

    pub fn prepare_bound_official_launch(
        &self,
        scope: AuthAccountScope<'_>,
        id: &str,
        model: Option<&str>,
        material: vw_agent_apps::apps::launch::request::LaunchMaterial,
        unchanged: impl FnOnce() -> bool,
    ) -> Result<AuthAccountLaunch, AuthErrorCode> {
        let lease = self.managed_official_lease(scope, id)?;
        let metadata = self.read_metadata(&scope, id)?;
        let credential = lease.read().map_err(|_| AuthErrorCode::ReauthRequired)?;
        let (app, identity) = match &credential {
            AccountCredential::ClaudeDirectory(directory)
                if scope.service == AuthService::ClaudeOfficial =>
            {
                let identity = vw_agent_apps::providers::claude_login::LoginMaterial::from_account(
                    directory.path(),
                    &vw_agent_apps::auth::claude_keychain::MacOsKeychain,
                )
                .and_then(|material| material.identity())
                .map_err(|_| AuthErrorCode::KeychainUnavailable)?
                .ok_or(AuthErrorCode::ReauthRequired)?;
                (AppId::Claude, identity)
            }
            AccountCredential::CodexAuth(auth) if scope.service == AuthService::CodexOauth => {
                (AppId::Codex, vw_agent_apps::auth::codex_refresh::managed_identity(auth)?)
            }
            _ => return Err(AuthErrorCode::Unsupported),
        };
        let actual: [u8; 32] = Sha256::digest(identity.as_bytes()).into();
        if actual != metadata.external_identity_sha256 {
            return Err(AuthErrorCode::IdentityMismatch);
        }
        if !unchanged() {
            return Err(AuthErrorCode::Conflict);
        }
        let launch = vw_agent_apps::apps::launch::account::prepare_account_launch_with_model(
            app,
            credential,
            material,
            Path::new("/tmp"),
            model,
        )
        .map_err(|_| AuthErrorCode::InvalidInput)?;
        Ok(AuthAccountLaunch { launch, lease })
    }

    pub fn claude_login_account(
        &self,
        tenant: &TenantScope,
        host: &str,
        id: &str,
    ) -> Result<
        (CredentialLease, vw_agent_apps::auth::credential_file::ClaudeAccountDirectory),
        String,
    > {
        let key = Self::key(host, AppId::Claude, id)?;
        if self
            .metadata
            .get(tenant, "agent_apps.auth_accounts", &key)
            .map_err(|_| "official account storage unavailable")?
            .as_deref()
            != Some("{\"configured\":true}")
        {
            return Err("official account not found".into());
        }
        let lease = self.credentials.lease(tenant, host, AppId::Claude, id, false)?;
        let AccountCredential::ClaudeDirectory(directory) = lease.read()? else {
            return Err("native login requires an existing directory account".into());
        };
        Ok((lease, directory))
    }
    pub fn archive_claude_default(
        &self,
        tenant: &TenantScope,
        host: &str,
        material: &vw_agent_apps::providers::claude_login::LoginMaterial,
        keychain: &dyn vw_agent_apps::auth::claude_keychain::ClaudeKeychain,
    ) -> Result<(), vw_agent_apps::providers::live::write_guard::WriteError> {
        use vw_agent_apps::providers::{
            claude_login::LoginMaterial, live::write_guard::WriteError,
        };
        let Some(identity) = material.identity()? else {
            return Ok(());
        };
        for id in self.list(tenant, host, AppId::Claude).map_err(|_| WriteError::Io)? {
            if let AccountCredential::ClaudeDirectory(dir) = self
                .credentials
                .read(tenant, host, AppId::Claude, &id)
                .map_err(|_| WriteError::Io)?
                && LoginMaterial::from_account(dir.path(), keychain)?.identity()?.as_ref()
                    == Some(&identity)
            {
                let (_lease, dir) = self
                    .claude_login_account(tenant, host, &id)
                    .map_err(|_| WriteError::Conflict)?;
                return material.archive(dir.path(), keychain);
            }
        }
        let id = format!(
            "native_{}",
            Sha256::digest(identity.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        self.register_claude_directory(tenant, host, &id).map_err(|_| WriteError::Io)?;
        let (_lease, dir) =
            self.claude_login_account(tenant, host, &id).map_err(|_| WriteError::Conflict)?;
        material.archive(dir.path(), keychain)
    }
}
