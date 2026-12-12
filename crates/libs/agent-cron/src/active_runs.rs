use super::CronJob;
use agent_config::runtime::Config;
use chrono::{DateTime, Utc};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveRun {
    pub execution_id: String,
    pub job_id: String,
    pub started_at: DateTime<Utc>,
    pub name: Option<String>,
    pub workspace: PathBuf,
}

static ACTIVE_RUNS: OnceLock<Mutex<BTreeMap<String, ActiveRun>>> = OnceLock::new();

fn runs() -> MutexGuard<'static, BTreeMap<String, ActiveRun>> {
    ACTIVE_RUNS
        .get_or_init(|| Mutex::new(BTreeMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn workspace(config: &Config) -> PathBuf {
    let path = if config.workspace_dir.is_absolute() {
        config.workspace_dir.clone()
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(&config.workspace_dir)
    };
    path.canonicalize().unwrap_or(path)
}

#[must_use]
pub struct ActiveRunGuard {
    execution_id: String,
}

pub fn register(config: &Config, job: &CronJob, started_at: DateTime<Utc>) -> ActiveRunGuard {
    let workspace = workspace(config);
    insert(&mut runs(), workspace, job, started_at)
}

pub fn register_if_idle(
    config: &Config,
    job: &CronJob,
    started_at: DateTime<Utc>,
) -> Option<ActiveRunGuard> {
    let workspace = workspace(config);
    let mut active = runs();
    if active.values().any(|run| run.workspace == workspace && run.job_id == job.id) {
        return None;
    }
    Some(insert(&mut active, workspace, job, started_at))
}

fn insert(
    active: &mut BTreeMap<String, ActiveRun>,
    workspace: PathBuf,
    job: &CronJob,
    started_at: DateTime<Utc>,
) -> ActiveRunGuard {
    let execution_id = uuid::Uuid::new_v4().to_string();
    let run = ActiveRun {
        execution_id: execution_id.clone(),
        job_id: job.id.clone(),
        started_at,
        name: job.name.clone(),
        workspace,
    };
    active.insert(execution_id.clone(), run);
    ActiveRunGuard { execution_id }
}

impl Drop for ActiveRunGuard {
    fn drop(&mut self) {
        runs().remove(&self.execution_id);
    }
}

pub fn snapshot(config: &Config) -> Vec<ActiveRun> {
    let workspace = workspace(config);
    runs().values().filter(|run| run.workspace == workspace).cloned().collect()
}
