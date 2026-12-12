//! Persist immutable bindings and permission choices in tenant/project scope.
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use vw_api_transport::{DEFAULT_USER_ID, TenantScope};
use crate::agent_binding::AgentBinding;

fn component(value: &str) -> Result<String> {
    if value.trim().is_empty() {
        bail!("session binding scope must be non-empty");
    }
    Ok(value.as_bytes().iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn storage_key(tenant: &TenantScope, project: &str, session: &str) -> Result<String> {
    let key = format!("{}:{}", component(project)?, component(session)?);
    if tenant.user_id().as_ref() == DEFAULT_USER_ID {
        return Ok(key);
    }
    Ok(format!("{}:{key}", component(tenant.user_id().as_ref())?))
}

fn store(home: &std::path::Path) -> Result<app_settings_store::settings_store::GatewaySettingsStore> {
    let database = agent_database::GlobalDatabase::for_home(home)?;
    app_settings_store::settings_store::GatewaySettingsStore::new(database)
}

pub async fn load_scoped(home: PathBuf, tenant: TenantScope, project: &str, session: &str) -> Result<Option<AgentBinding>> {
    let key = storage_key(&tenant, project, session)?;
    agent_database::run_isolated(move || read_binding(&store(&home)?, &tenant, &key)).await?
}

/// Read scoped roles on the caller's isolated database thread, opening one settings store.
pub fn load_scoped_agent_keys<'a>(
    home: &Path,
    tenant: &TenantScope,
    project: &str,
    sessions: impl Iterator<Item = &'a str>,
) -> Result<Vec<Option<String>>> {
    project_scoped_bindings(home, tenant, project, sessions, |binding| binding.agent)
}

/// Read the display identity of each requested session in order.
pub fn load_scoped_agent_identities<'a>(
    home: &Path,
    tenant: &TenantScope,
    project: &str,
    sessions: impl Iterator<Item = &'a str>,
) -> Result<Vec<Option<vw_api_chat_identity::SessionAgentIdentity>>> {
    project_scoped_bindings(home, tenant, project, sessions, |binding| binding.identity())
}

fn project_scoped_bindings<'a, T>(
    home: &Path,
    tenant: &TenantScope,
    project: &str,
    sessions: impl Iterator<Item = &'a str>,
    project_binding: impl Fn(AgentBinding) -> T,
) -> Result<Vec<Option<T>>> {
    let mut sessions = sessions.peekable();
    if sessions.peek().is_none() {
        return Ok(Vec::new());
    }
    let store = store(home)?;
    sessions
        .map(|session| {
            let key = storage_key(tenant, project, session)?;
            Ok(read_binding(&store, tenant, &key)?.map(&project_binding))
        })
        .collect()
}

fn read_binding(
    store: &app_settings_store::settings_store::GatewaySettingsStore,
    tenant: &TenantScope,
    key: &str,
) -> Result<Option<AgentBinding>> {
    store
        .get(tenant, "session.agent-binding", key)?
        .map(|payload| {
            let mut binding: AgentBinding = serde_json::from_str(&payload)?;
            if binding.is_employee() {
                binding.defaults.restrict_for_employee();
                binding.allowed_skills.clear();
                binding.allowed_tools.clear();
            }
            Ok(binding)
        })
        .transpose()
}

pub async fn save_scoped(
    home: PathBuf, tenant: TenantScope,
    project: &str,
    session: &str,
    binding: &AgentBinding,
) -> Result<()> {
    let key = storage_key(&tenant, project, session)?;
    let payload = serde_json::to_string(binding)?;
    agent_database::run_isolated(move || {
        store(&home)?.upsert(&tenant, "session.agent-binding", &key, &payload)
    })
    .await?
}

/// Immutable agent binding and the persisted session permission choice.
pub struct SessionSettings {
    pub binding: Option<AgentBinding>,
    pub full_access: Option<bool>,
}

impl SessionSettings {
    pub async fn load(home: PathBuf, tenant: TenantScope, project: &str, session: &str) -> Result<Self> {
        let key = storage_key(&tenant, project, session)?;
        agent_database::run_isolated(move || {
            let store = store(&home)?;
            let binding = read_binding(&store, &tenant, &key)?;
            let full_access = if binding.as_ref().is_some_and(AgentBinding::is_employee) {
                Some(false)
            } else {
                store
                    .get(&tenant, "session.full-access", &key)?
                    .as_deref()
                    .map(serde_json::from_str)
                    .transpose()?
            };
            Ok(Self { binding, full_access })
        })
        .await?
    }

    pub async fn save(&self, home: PathBuf, tenant: TenantScope, project: &str, session: &str) -> Result<()> {
        let key = storage_key(&tenant, project, session)?;
        let binding = self.binding.clone();
        let full_access = self.full_access;
        agent_database::run_isolated(move || {
            let store = store(&home)?;
            if let Some(binding) = binding {
                store.upsert(
                    &tenant,
                    "session.agent-binding",
                    &key,
                    &serde_json::to_string(&binding)?,
                )?;
            }
            if let Some(full_access) = full_access {
                store.upsert(
                    &tenant,
                    "session.full-access",
                    &key,
                    &serde_json::to_string(&full_access)?,
                )?;
            }
            Ok(())
        })
        .await?
    }

    pub async fn remove(&self, home: PathBuf, tenant: TenantScope, project: &str, session: &str) -> Result<()> {
        let key = storage_key(&tenant, project, session)?;
        let has_binding = self.binding.is_some();
        let has_full_access = self.full_access.is_some();
        agent_database::run_isolated(move || {
            let store = store(&home)?;
            if has_binding {
                store.delete(&tenant, "session.agent-binding", &key)?;
            }
            if has_full_access {
                store.delete(&tenant, "session.full-access", &key)?;
            }
            Ok(())
        })
        .await?
    }
}

/// Read a persisted permission choice for automation without granting or storing a default.
pub async fn confirmed_full_access(home: PathBuf, tenant: TenantScope, project: &str, session: &str) -> Result<bool> {
    let key = storage_key(&tenant, project, session)?;
    agent_database::run_isolated(move || {
        let store = store(&home)?;
        if read_binding(&store, &tenant, &key)?.is_some_and(|binding| binding.is_employee()) {
            return Ok(false);
        }
        Ok(store.get(&tenant, "session.full-access", &key)?
            .as_deref()
            .map(serde_json::from_str::<bool>)
            .transpose()?
            .unwrap_or(false))
    })
    .await?
}

// Persist the session choice separately from the immutable agent defaults snapshot.
static FULL_ACCESS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn resolve_full_access_scoped(
    home: PathBuf, tenant: TenantScope,
    project: &str,
    session: &str,
    explicit: Option<bool>,
    initial: bool,
) -> Result<bool> {
    let _guard = FULL_ACCESS.lock().await;
    let key = storage_key(&tenant, project, session)?;
    agent_database::run_isolated(move || {
        let store = store(&home)?;
        if read_binding(&store, &tenant, &key)?.is_some_and(|binding| binding.is_employee()) {
            return Ok(false);
        }
        let previous = store.get(&tenant, "session.full-access", &key)?;
        let enabled = match explicit {
            Some(enabled) => enabled,
            None => previous
                .as_deref()
                .map(serde_json::from_str::<bool>)
                .transpose()?
                .unwrap_or(initial),
        };
        store.upsert(&tenant, "session.full-access", &key, &serde_json::to_string(&enabled)?)?;
        Ok(enabled)
    })
    .await?
}
