use super::{Error, cleanup, registry};
use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

static CREATED: LazyLock<Notify> = LazyLock::new(Notify::new);
static PENDING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
pub fn created(scope: &vw_api_transport::ProjectScope) {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).insert(registry::key(scope));
    CREATED.notify_one();
}

pub struct HostCleanup {
    stop: CancellationToken,
}
impl Drop for HostCleanup {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}
impl HostCleanup {
    pub fn start() -> Result<Self, Error> {
        let root = config_runtime_paths::home_config_dir(&crate::global::paths().home)
            .join("storage")
            .join("worktree-cleanup");
        std::fs::create_dir_all(&root)?;
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("host.lock"))?;
        let stop = CancellationToken::new();
        let stopped = stop.clone();
        tokio::spawn(async move {
            while lock.try_lock().is_err() {
                tokio::select! {
                    biased;
                    _ = stopped.cancelled() => return,
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {},
                }
            }
            let _owner = lock;
            let mut interval = tokio::time::interval(Duration::from_secs(60 * 60));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut next_pass = tokio::time::Instant::now();
            loop {
                let periodic = tokio::select! {
                    biased;
                    _ = stopped.cancelled() => break,
                    _ = interval.tick() => true,
                    _ = CREATED.notified() => false,
                };
                tokio::select! {
                    biased;
                    _ = stopped.cancelled() => break,
                    _ = tokio::time::sleep_until(next_pass) => {},
                }
                let pending =
                    std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
                if !periodic && pending.is_empty() {
                    continue;
                }
                if maintain(&stopped, (!periodic).then_some(pending)).await.is_err() {
                    tracing::warn!("Managed worktree maintenance pass failed");
                }
                next_pass = tokio::time::Instant::now() + Duration::from_secs(60);
            }
        });
        Ok(Self { stop })
    }
}
async fn maintain(stop: &CancellationToken, pending: Option<HashSet<String>>) -> Result<(), Error> {
    let keys = match pending {
        Some(keys) => {
            keys.into_iter().map(|key| vec!["managed-worktrees".to_owned(), key]).collect()
        }
        None => crate::storage::list_strict(&["managed-worktrees"])
            .await
            .map_err(|e| Error::Invalid(e.to_string()))?,
    };
    let mut visited = HashSet::new();
    let mut registry_failures = 0usize;
    let mut project_failures = 0usize;
    for key in keys {
        if stop.is_cancelled() {
            break;
        }
        let parts = key.iter().map(String::as_str).collect::<Vec<_>>();
        let records: Vec<registry::Record> = match crate::storage::read(&parts).await {
            Ok(records) => records,
            Err(_) => {
                registry_failures += 1;
                continue;
            }
        };
        for record in records {
            if stop.is_cancelled() {
                break;
            }
            if !visited.insert(record.scope.clone()) {
                continue;
            }
            let scope = record.scope;
            let result = async {
                let Some(project) =
                    crate::project::get(&scope).await.map_err(|e| Error::Invalid(e.to_string()))?
                else {
                    return Ok(());
                };
                let settings = crate::config::get_global_for_tenant(scope.tenant_scope())
                    .await
                    .map_err(|e| Error::Invalid(e.to_string()))?
                    .worktree_settings;
                cleanup::refresh(&scope, std::path::Path::new(&project.worktree), &settings, stop)
                    .await?;
                Ok::<(), Error>(())
            }
            .await;
            if result.is_err() {
                project_failures += 1;
            }
        }
    }
    if registry_failures > 0 || project_failures > 0 {
        tracing::warn!(
            registry_failures,
            project_failures,
            "Managed worktree maintenance completed with failures"
        );
    }
    Ok(())
}
