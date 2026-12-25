use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use agent_approval::ApprovalManager;
use agent_config::runtime as config;
use agent_project::instance;
use vw_api_transport::id::TenantScope;

pub use agent_approval::ACP_APPROVAL_CHANNEL;

type ApprovalKey = (TenantScope, String);
static APPROVAL_MANAGERS: LazyLock<Mutex<HashMap<ApprovalKey, Arc<ApprovalManager>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub async fn approval_manager_for_current_instance(tenant: TenantScope) -> Arc<ApprovalManager> {
    let key = (tenant, normalize_directory_key(&instance::directory()));

    if let Ok(lock) = APPROVAL_MANAGERS.lock()
        && let Some(existing) = lock.get(&key)
    {
        return existing.clone();
    }

    let config = config::get().await;
    let manager = Arc::new(ApprovalManager::from_config(&config.autonomy));

    let mut lock = APPROVAL_MANAGERS.lock().unwrap_or_else(|error| error.into_inner());
    lock.entry(key).or_insert_with(|| manager.clone()).clone()
}

pub fn approval_managers_for_tenant(tenant: &TenantScope) -> Vec<Arc<ApprovalManager>> {
    let lock = APPROVAL_MANAGERS.lock().unwrap_or_else(|error| error.into_inner());
    lock.iter()
        .filter(|((scope, _), _)| scope == tenant)
        .map(|(_, manager)| manager.clone())
        .collect()
}

pub fn clear_approval_manager_for_directory(directory: &str) {
    if let Ok(mut lock) = APPROVAL_MANAGERS.lock() {
        let directory = normalize_directory_key(directory);
        lock.retain(|(_, key), _| key != &directory);
    }
}

fn normalize_directory_key(directory: &str) -> String {
    std::fs::canonicalize(directory)
        .unwrap_or_else(|_| std::path::PathBuf::from(directory))
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
#[path = "approval_state_tests.rs"]
mod approval_state_tests;
