#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

//! 任务执行器的 state.rs 子模块。

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

pub use super::TaskLogStream;

pub struct TaskExecutorState {
    pub running_tasks: Vec<String>,
    pub max_concurrent: u32,
    pub simulation_delay_ms: u64,
    pub log_receivers: HashMap<String, Receiver<TaskLogStream>>,
    log_senders: HashMap<String, Sender<TaskLogStream>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorktreeState {
    Idle,
    Busy,
    Tainted,
    Recycling,
    Dead,
}

#[derive(Debug, Clone)]
pub struct WorktreePoolSnapshot {
    pub repo_root: String,
    pub pool_root: String,
    pub base_branch: String,
    pub idle_count: usize,
    pub busy_count: usize,
    pub tainted_count: usize,
    pub recycling_count: usize,
    pub dead_count: usize,
    pub merge_target_locks: Vec<(String, String)>,
    pub slots: Vec<WorktreeSlotSnapshot>,
}

#[derive(Debug, Clone)]
pub struct WorktreeSlotSnapshot {
    pub agent_id: Option<String>,
    pub run_id: Option<String>,
    pub id: String,
    pub path: String,
    pub branch: String,
    pub state: WorktreeState,
    pub leased_task_id: Option<String>,
    pub taint_reason: Option<String>,
}

impl WorktreeState {
    pub fn from_gateway(
        state: vw_api_task::TaskPoolWorktreeSlotStateDto,
    ) -> Self {
        use vw_api_task::TaskPoolWorktreeSlotStateDto;

        match state {
            TaskPoolWorktreeSlotStateDto::Idle => Self::Idle,
            TaskPoolWorktreeSlotStateDto::Busy => Self::Busy,
            TaskPoolWorktreeSlotStateDto::Tainted => Self::Tainted,
            TaskPoolWorktreeSlotStateDto::Recycling => Self::Recycling,
            TaskPoolWorktreeSlotStateDto::Dead => Self::Dead,
        }
    }
}

impl WorktreePoolSnapshot {
    pub fn from_gateway_response(
        snapshot: vw_api_task::TaskPoolWorktreeSnapshotResponse,
    ) -> Self {
        Self {
            repo_root: snapshot.repo_root,
            pool_root: snapshot.pool_root,
            base_branch: snapshot.base_branch,
            idle_count: snapshot.idle_count as usize,
            busy_count: snapshot.busy_count as usize,
            tainted_count: snapshot.tainted_count as usize,
            recycling_count: snapshot.recycling_count as usize,
            dead_count: snapshot.dead_count as usize,
            merge_target_locks: snapshot
                .merge_target_locks
                .into_iter()
                .map(|lock| (lock.target_branch, lock.task_id.0))
                .collect(),
            slots: snapshot
                .slots
                .into_iter()
                .map(|slot| WorktreeSlotSnapshot {
                    agent_id: slot.agent_id,
                    run_id: slot.run_id,
                    id: slot.id,
                    path: slot.path,
                    branch: slot.branch,
                    state: WorktreeState::from_gateway(slot.state),
                    leased_task_id: slot.leased_task_id.map(|task_id| task_id.0),
                    taint_reason: slot.taint_reason,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct WorktreeEntry {
    pub(super) path: String,
    pub(super) branch: Option<String>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct SelectedExecutionWorkspace {
    pub slot_id: Option<String>,
    pub execution_path: String,
    pub selected_worktree_path: Option<String>,
    pub selected_worktree_branch: Option<String>,
    pub merge_target_branch: Option<String>,
    pub project_path: String,
}

pub struct WorktreeClaimGuard {
    claimed_path: Option<String>,
}

impl WorktreeClaimGuard {
    pub(super) fn new(claimed_path: Option<String>) -> Self {
        Self { claimed_path }
    }
}

impl Drop for WorktreeClaimGuard {
    fn drop(&mut self) {
        if let Some(path) = self.claimed_path.take() {
            super::worktree_admin::release_claimed_worktree(&path);
        }
    }
}

static CLAIMED_WORKTREES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

pub(super) fn claimed_worktrees() -> &'static Mutex<HashSet<String>> {
    CLAIMED_WORKTREES.get_or_init(|| Mutex::new(HashSet::new()))
}

impl Default for TaskExecutorState {
    fn default() -> Self {
        Self {
            running_tasks: Vec::new(),
            max_concurrent: 3,
            simulation_delay_ms: 2000,
            log_receivers: HashMap::new(),
            log_senders: HashMap::new(),
        }
    }
}

impl TaskExecutorState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn can_start_more(&self) -> bool {
        (self.running_tasks.len() as u32) < self.max_concurrent
    }

    pub fn is_running(&self, task_id: &str) -> bool {
        self.running_tasks.contains(&task_id.to_string())
    }

    pub fn start_task(&mut self, task_id: &str) {
        if !self.running_tasks.contains(&task_id.to_string()) {
            self.running_tasks.push(task_id.to_string());
        }
    }

    pub fn finish_task(&mut self, task_id: &str) {
        self.running_tasks.retain(|id| id != task_id);
        self.log_receivers.remove(task_id);
        self.log_senders.remove(task_id);
    }

    pub fn register_log_channel(&mut self, task_id: String) {
        let (tx, rx) = mpsc::channel();
        self.log_senders.insert(task_id.clone(), tx);
        self.log_receivers.insert(task_id, rx);
    }

    pub fn get_log_sender(&self, task_id: &str) -> Option<Sender<TaskLogStream>> {
        self.log_senders.get(task_id).cloned()
    }

    pub fn poll_task_logs(&mut self, task_id: &str) -> Vec<TaskLogStream> {
        self.poll_task_logs_all(task_id)
    }

    pub fn poll_task_logs_all(&mut self, task_id: &str) -> Vec<TaskLogStream> {
        let mut logs = Vec::new();
        if let Some(receiver) = self.log_receivers.get(task_id) {
            while let Ok(log) = receiver.try_recv() {
                logs.push(log);
            }
        }
        logs
    }

    pub fn get_all_running_logs(&mut self) -> Vec<(String, Vec<TaskLogStream>)> {
        let running = self.running_tasks.clone();
        running
            .into_iter()
            .map(|task_id| {
                let logs = self.poll_task_logs(&task_id);
                (task_id, logs)
            })
            .filter(|(_, logs)| !logs.is_empty())
            .collect()
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod state_tests;
