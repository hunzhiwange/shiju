//! 子智能体后台任务的会话级生命周期协调器。
//!
//! 调用者须先校验当前租户及会话归属；此处仅持有已授权任务的运行状态。

#[path = "mailbox.rs"]
pub mod mailbox;
use mailbox::Mailbox;
#[path = "continuation.rs"]
mod continuation;
pub use continuation::{MAX_FOLLOWUP_BYTES, PendingFollowupMessage, followup_preview_id, record_followup_user_message};
#[path = "delivery.rs"]
mod delivery;

use anyhow::{Result, bail};
use config_agent::{DEFAULT_MAX_PARALLEL_SUBAGENTS, MAX_PARALLEL_SUBAGENTS};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio_util::sync::CancellationToken;
use session_port::child_agent::ChildAgentFollowup;

pub use session_port::child_agent::{ChildAgentTaskState, ChildAgentTaskSnapshot, WaitCondition, ChildAgentWaitOutcome};

#[derive(Debug)]
struct TaskEntry {
    snapshot: ChildAgentTaskSnapshot,
    cancellation: CancellationToken,
    turn_cancellation: CancellationToken,
    pending_followups: Vec<std::sync::Weak<PendingFollowupMessage>>,
    sequence: u64,
    scoped: bool,
}

#[derive(Debug, Default)]
struct CoordinatorState {
    tasks: HashMap<String, TaskEntry>,
    continuations: HashMap<String, tokio::sync::mpsc::Sender<ChildAgentFollowup>>,
    version: u64,
    mailboxes: HashMap<String, Mailbox>,
    teams: HashMap<String, TeamCapacity>,
    execution: HashMap<String, TrackedExecution>,
}

#[derive(Debug)]
struct TrackedExecution {
    permit: Arc<Mutex<Option<OwnedSemaphorePermit>>>,
    ancestors: Vec<String>,
    cancellation: CancellationToken,
}

#[derive(Debug)]
struct TeamCapacity {
    configured_limit: usize,
    ceiling: usize,
    semaphore: Arc<Semaphore>,
}

impl TeamCapacity {
    fn new(limit: usize) -> Self {
        Self {
            configured_limit: limit,
            ceiling: MAX_PARALLEL_SUBAGENTS,
            semaphore: Arc::new(Semaphore::new(limit)),
        }
    }
}

#[derive(Debug)]
struct CoordinatorInner {
    state: Mutex<CoordinatorState>,
    changed: watch::Sender<u64>,
    blocking_changed: Condvar,
    max_terminal_per_parent: usize,
}

/// 可在多个 AgentTool 实例之间共享的子任务协调器。
#[derive(Debug, Clone)]
pub struct ChildAgentCoordinator {
    inner: Arc<CoordinatorInner>,
}

/// A registered child turn whose runtime entry belongs to its execution scope.
pub struct ScopedChildExecution {
    coordinator: ChildAgentCoordinator,
    parent: String,
    child: String,
    cancellation: CancellationToken,
}

impl ScopedChildExecution {
    pub fn cancellation_token(&self) -> CancellationToken {
        self.cancellation.clone()
    }

    pub fn pause(&self) {
        self.coordinator.pause_execution(&self.child);
    }

    pub async fn resume(&self) -> Result<()> {
        self.coordinator.resume_execution(&self.child).await
    }

    pub fn finish(&self, output: Option<&str>, error: Option<&str>) -> Result<()> {
        let state = if error.is_some() {
            ChildAgentTaskState::Failed
        } else {
            ChildAgentTaskState::Succeeded
        };
        self.coordinator.transition(
            &self.parent,
            &self.child,
            state,
            None,
            output.map(str::to_owned),
            error.map(str::to_owned),
        )?;
        Ok(())
    }
}

impl Drop for ScopedChildExecution {
    fn drop(&mut self) {
        self.cancellation.cancel();
        let _ = self.coordinator.cancel_descendants(&self.parent, std::slice::from_ref(&self.child));
        let version = {
            let mut state = self.coordinator.lock_state();
            state.execution.remove(&self.child);
            state.tasks.remove(&self.child);
            state.mailboxes.remove(&self.child);
            state.continuations.remove(&self.child);
            state.version = state.version.saturating_add(1);
            state.version
        };
        self.coordinator.publish_change(version);
    }
}

static GLOBAL_COORDINATOR: OnceLock<ChildAgentCoordinator> = OnceLock::new();

pub fn global_child_agent_coordinator() -> ChildAgentCoordinator {
    GLOBAL_COORDINATOR.get_or_init(|| ChildAgentCoordinator::new(128)).clone()
}

impl ChildAgentCoordinator {
    pub fn new(max_terminal_per_parent: usize) -> Self {
        let (changed, _) = watch::channel(0);
        Self {
            inner: Arc::new(CoordinatorInner {
                state: Mutex::new(CoordinatorState::default()),
                changed,
                blocking_changed: Condvar::new(),
                max_terminal_per_parent: max_terminal_per_parent.max(1),
            }),
        }
    }

    pub(crate) fn configure_team_capacity(&self, session_id: &str, limit: usize) {
        let mut state = self.lock_state();
        if state.tasks.contains_key(session_id) {
            return;
        }
        let limit = limit.clamp(1, MAX_PARALLEL_SUBAGENTS);
        state.teams
            .entry(session_id.to_string())
            .and_modify(|capacity| capacity.configured_limit = limit)
            .or_insert_with(|| TeamCapacity::new(limit));
    }

    /// 根会话不占额度。已注册的后代共享根会话团队的执行许可。
    pub fn team_capacity(&self, session_id: &str) -> Arc<Semaphore> {
        self.team_capacity_with_ceiling(session_id, MAX_PARALLEL_SUBAGENTS)
    }

    /// Set a ceiling before starting the team. In-flight permits retain their semaphore.
    pub fn cap_team_capacity(&self, root: &str, max: usize) -> Arc<Semaphore> {
        self.team_capacity_with_ceiling(root, max.clamp(1, MAX_PARALLEL_SUBAGENTS))
    }

    fn team_capacity_with_ceiling(&self, session_id: &str, ceiling: usize) -> Arc<Semaphore> {
        let mut state = self.lock_state();
        let mut root = session_id.to_string();
        let mut visited = HashSet::new();
        while visited.insert(root.clone()) {
            let Some(entry) = state.tasks.get(&root) else { break };
            root = entry.snapshot.parent_session_id.clone();
        }
        let capacity = state
            .teams
            .entry(root)
            .or_insert_with(|| TeamCapacity::new(DEFAULT_MAX_PARALLEL_SUBAGENTS));
        capacity.ceiling = capacity.ceiling.min(ceiling);
        let limit = capacity.configured_limit.min(capacity.ceiling);
        // Existing permits and waiters must stay on the same semaphore.
        if let Some(semaphore) = Arc::get_mut(&mut capacity.semaphore)
            && semaphore.available_permits() != limit
        {
            *semaphore = Semaphore::new(limit);
        }
        capacity.semaphore.clone()
    }

    pub fn start_scoped_child(
        &self,
        parent: &str,
        child: &str,
        agent: &str,
        task: &str,
        permit: OwnedSemaphorePermit,
    ) -> Result<ScopedChildExecution> {
        let cancellation = self.register_task(parent, child, agent, task, true)?;
        let execution = ScopedChildExecution {
            coordinator: self.clone(),
            parent: parent.into(),
            child: child.into(),
            cancellation,
        };
        if !self.mark_running(parent, child)? {
            bail!("child agent execution cancelled");
        }
        self.track_execution(child, permit);
        Ok(execution)
    }

    pub fn track_execution(
        &self,
        child: &str,
        permit: OwnedSemaphorePermit,
    ) -> Arc<Mutex<Option<OwnedSemaphorePermit>>> {
        let permit = Arc::new(Mutex::new(Some(permit)));
        let mut state = self.lock_state();
        let mut ancestors = Vec::new();
        let mut current = child;
        while let Some(entry) = state.tasks.get(current) {
            let parent = &entry.snapshot.parent_session_id;
            if ancestors.contains(parent) || parent == child {
                break;
            }
            ancestors.push(parent.clone());
            if let Some(execution) = state.execution.get(parent) {
                for ancestor in &execution.ancestors {
                    if ancestor == child || ancestors.contains(ancestor) {
                        break;
                    }
                    ancestors.push(ancestor.clone());
                }
                break;
            }
            current = parent;
        }
        let cancellation = state.tasks.get(child)
            .map(|entry| entry.cancellation.clone())
            .unwrap_or_default();
        state.execution.insert(child.into(), TrackedExecution {
            permit: permit.clone(),
            ancestors,
            cancellation,
        });
        permit
    }

    /// 等待后代期间让出许可，避免满额团队中的父子互相等待。
    pub fn pause_execution(&self, session: &str) -> bool {
        let state = self.lock_state();
        if let Some(execution) = state.execution.get(session) {
            return execution.permit.lock().unwrap_or_else(|e| e.into_inner()).take().is_some();
        }
        false
    }

    pub async fn resume_execution(&self, session: &str) -> Result<()> {
        let (slot, cancellation) = {
            let state = self.lock_state();
            let Some(execution) = state.execution.get(session) else {
                return Ok(());
            };
            let slot = &execution.permit;
            let cancellation = state.tasks.get(session).map(|entry| entry.cancellation.clone());
            if cancellation.as_ref().is_some_and(CancellationToken::is_cancelled) {
                bail!("child agent execution cancelled");
            }
            if slot.lock().unwrap_or_else(|error| error.into_inner()).is_some() {
                return Ok(());
            }
            (slot.clone(), cancellation)
        };
        let acquire = self.team_capacity(session).acquire_owned();
        let permit = if let Some(cancellation) = cancellation {
            tokio::select! {
                biased;
                _ = cancellation.cancelled() => bail!("child agent execution cancelled"),
                permit = acquire => permit?,
            }
        } else {
            acquire.await?
        };
        let state = self.lock_state();
        if let Some(entry) = state.tasks.get(session)
            && entry.cancellation.is_cancelled()
        {
            bail!("child agent execution cancelled");
        }
        if state.execution.get(session).is_some_and(|current| Arc::ptr_eq(&current.permit, &slot)) {
            let mut slot = slot.lock().unwrap_or_else(|error| error.into_inner());
            if slot.is_none() {
                *slot = Some(permit);
            }
        }
        Ok(())
    }

    pub fn finish_execution(&self, session: &str) {
        let version = {
            let mut state = self.lock_state();
            if state.execution.remove(session).is_none() {
                return;
            }
            state.version = state.version.saturating_add(1);
            state.version
        };
        self.publish_change(version);
    }

    /// Stop live workers in this subtree, including completed sessions that can accept follow-ups.
    /// Their worker guards remove the execution records only after the runtime has stopped.
    pub async fn close_descendant_runtimes(&self, parent: &str, timeout: Duration) -> bool {
        let mut changed = self.inner.changed.subscribe();
        tokio::time::timeout(timeout, async {
            loop {
                let live = self.lock_state().execution.values()
                    .filter(|execution| execution.ancestors.iter().any(|ancestor| ancestor == parent))
                    .map(|execution| execution.cancellation.clone())
                    .collect::<Vec<_>>();
                if live.is_empty() {
                    return;
                }
                for cancellation in live {
                    cancellation.cancel();
                }
                let _ = changed.changed().await;
            }
        }).await.is_ok()
    }

    pub fn register(
        &self,
        parent_session_id: &str,
        child_session_id: &str,
        agent: &str,
        task: &str,
    ) -> Result<CancellationToken> {
        self.register_task(parent_session_id, child_session_id, agent, task, false)
    }

    fn register_task(
        &self,
        parent_session_id: &str,
        child_session_id: &str,
        agent: &str,
        task: &str,
        scoped: bool,
    ) -> Result<CancellationToken> {
        for (name, value) in [
            ("parent session ID", parent_session_id),
            ("child session ID", child_session_id),
            ("agent", agent),
            ("task", task),
        ] {
            if value.trim().is_empty() {
                bail!("child agent {name} must not be empty");
            }
        }

        let cancellation = CancellationToken::new();
        let now = current_time_ms();
        let version = {
            let mut state = self.lock_state();
            if parent_session_id == child_session_id {
                bail!("child agent cannot be its own parent");
            }
            let mut ancestor = parent_session_id;
            let mut visited = HashSet::new();
            while let Some(entry) = state.tasks.get(ancestor) {
                if !visited.insert(ancestor) {
                    bail!("child agent ancestor cycle detected");
                }
                if entry.cancellation.is_cancelled() {
                    bail!("child agent parent was cancelled");
                }
                ancestor = &entry.snapshot.parent_session_id;
            }
            if state.tasks.contains_key(child_session_id) {
                bail!("child agent task '{child_session_id}' is already registered");
            }
            state.version = state.version.saturating_add(1);
            let sequence = state.version;
            state.tasks.insert(
                child_session_id.to_string(),
                TaskEntry {
                    snapshot: ChildAgentTaskSnapshot {
                        parent_session_id: parent_session_id.to_string(),
                        child_session_id: child_session_id.to_string(),
                        agent: agent.to_string(),
                        task: task.to_string(),
                        turn: 1,
                        state: ChildAgentTaskState::Queued,
                        output: None,
                        error: None,
                        created_ms: now,
                        started_ms: None,
                        updated_ms: now,
                    },
                    cancellation: cancellation.clone(),
                    turn_cancellation: cancellation.child_token(),
                    pending_followups: Vec::new(),
                    sequence,
                    scoped,
                },
            );
            state.version
        };
        self.publish_change(version);
        Ok(cancellation)
    }

    pub fn mark_running(
        &self,
        parent_session_id: &str,
        child_session_id: &str,
    ) -> Result<bool> {
        self.transition(
            parent_session_id,
            child_session_id,
            ChildAgentTaskState::Running,
            None,
            None,
            None,
        )
    }

    pub fn mark_succeeded(
        &self,
        parent_session_id: &str,
        child_session_id: &str,
        output: impl Into<String>,
    ) -> Result<bool> {
        self.transition(
            parent_session_id,
            child_session_id,
            ChildAgentTaskState::Succeeded,
            None,
            Some(output.into()),
            None,
        )
    }

    pub fn mark_failed(
        &self,
        parent_session_id: &str,
        child_session_id: &str,
        error: impl Into<String>,
    ) -> Result<bool> {
        self.transition(
            parent_session_id,
            child_session_id,
            ChildAgentTaskState::Failed,
            None,
            None,
            Some(error.into()),
        )
    }

    pub fn finish_turn(
        &self,
        parent: &str,
        child: &str,
        turn: u64,
        output: Option<String>,
        error: Option<String>,
    ) -> Result<bool> {
        let next = if error.is_some() {
            ChildAgentTaskState::Failed
        } else {
            ChildAgentTaskState::Succeeded
        };
        self.transition(parent, child, next, Some(turn), output, error)
    }

    pub fn cancel(&self, parent_session_id: &str, child_session_id: &str) -> Result<bool> {
        let version = {
            let mut state = self.lock_state();
            let entry = task_for_parent_mut(&mut state, parent_session_id, child_session_id)?;
            if entry.cancellation.is_cancelled() {
                return Ok(false);
            }
            entry.snapshot.state = ChildAgentTaskState::Cancelled;
            entry.snapshot.error = Some("cancelled by parent agent".to_string());
            entry.snapshot.updated_ms = current_time_ms();
            entry.cancellation.cancel();
            state.version = state.version.saturating_add(1);
            let sequence = state.version;
            state
                .tasks
                .get_mut(child_session_id)
                .expect("validated child task should remain present")
                .sequence = sequence;
            prune_terminal_tasks_for_ancestors(
                &mut state,
                parent_session_id,
                self.inner.max_terminal_per_parent,
            );
            state.version
        };
        self.publish_change(version);
        Ok(true)
    }

    pub fn snapshots(
        &self,
        parent_session_id: &str,
        child_session_ids: &[String],
    ) -> Result<Vec<ChildAgentTaskSnapshot>> {
        snapshots_from_state(&self.lock_state(), parent_session_id, child_session_ids)
    }

    pub fn snapshot(&self, parent: &str, child: &str) -> Option<ChildAgentTaskSnapshot> {
        self.lock_state()
            .tasks
            .get(child)
            .filter(|entry| entry.snapshot.parent_session_id == parent)
            .map(|entry| entry.snapshot.clone())
    }

    /// Look up a workflow execution after the caller has authorized its stored session.
    pub fn scoped_child_snapshot(&self, child: &str) -> Option<ChildAgentTaskSnapshot> {
        self.lock_state()
            .tasks
            .get(child)
            .filter(|entry| entry.scoped)
            .map(|entry| entry.snapshot.clone())
    }

    /// The trusted child executor uses this identity to publish its existing chat stream.
    pub fn running_child_turn(&self, child: &str) -> Option<u64> {
        self.lock_state().tasks.get(child)
            .filter(|entry| entry.snapshot.state == ChildAgentTaskState::Running && !entry.cancellation.is_cancelled())
            .map(|entry| entry.snapshot.turn)
    }

    /// 查找当前会话父链中与候选任务相同的既有委派。
    ///
    /// 子智能体启动时，其自身会话 ID 对应协调器中的一条子任务记录。沿该记录
    /// 向上遍历即可在创建新 Session 前拒绝把祖先交下来的同一任务再次委派。
    pub fn matching_ancestor_task(
        &self,
        parent_session_id: &str,
        task: &str,
    ) -> Result<Option<ChildAgentTaskSnapshot>> {
        if parent_session_id.trim().is_empty() {
            bail!("child agent parent session ID must not be empty");
        }
        if task.trim().is_empty() {
            bail!("child agent task must not be empty");
        }

        let state = self.lock_state();
        let candidate = normalized_task(task);
        let mut current_session_id = parent_session_id.to_string();
        let mut visited = HashSet::new();
        while let Some(entry) = state.tasks.get(&current_session_id) {
            if !visited.insert(current_session_id.clone()) {
                bail!("child agent ancestor cycle detected at '{current_session_id}'");
            }
            if normalized_task(&entry.snapshot.task) == candidate {
                return Ok(Some(entry.snapshot.clone()));
            }
            current_session_id = entry.snapshot.parent_session_id.clone();
        }
        Ok(None)
    }

    #[allow(dead_code)] // 后续 plan-run 接线前先提供可复用的递归查询边界。
    pub fn descendant_snapshots(
        &self,
        parent_session_id: &str,
        child_session_ids: &[String],
    ) -> Result<Vec<ChildAgentTaskSnapshot>> {
        descendant_snapshots_from_state(&self.lock_state(), parent_session_id, child_session_ids)
    }

    pub async fn wait(
        &self,
        parent_session_id: &str,
        child_session_ids: &[String],
        condition: WaitCondition,
        timeout: Duration,
    ) -> Result<ChildAgentWaitOutcome> {
        let mut changed = self.inner.changed.subscribe();
        let deadline = Instant::now().checked_add(timeout).unwrap_or_else(Instant::now);

        loop {
            let tasks = self.snapshots(parent_session_id, child_session_ids)?;
            if wait_satisfied(&tasks, condition) {
                return Ok(ChildAgentWaitOutcome { tasks, timed_out: false });
            }

            let now = Instant::now();
            if now >= deadline {
                return Ok(ChildAgentWaitOutcome { tasks, timed_out: true });
            }
            let remaining = deadline.saturating_duration_since(now);
            if tokio::time::timeout(remaining, changed.changed()).await.is_err() {
                let tasks = self.snapshots(parent_session_id, child_session_ids)?;
                return Ok(ChildAgentWaitOutcome { tasks, timed_out: true });
            }
        }
    }

    #[allow(dead_code)] // 后续 plan-run 接线前先提供可复用的递归等待边界。
    pub async fn wait_for_descendants(
        &self,
        parent_session_id: &str,
        child_session_ids: &[String],
        timeout: Duration,
    ) -> Result<ChildAgentWaitOutcome> {
        let mut changed = self.inner.changed.subscribe();
        let deadline = Instant::now().checked_add(timeout).unwrap_or_else(Instant::now);

        loop {
            let tasks = self.descendant_snapshots(parent_session_id, child_session_ids)?;
            if tasks.iter().all(|task| task.state.is_terminal()) {
                tokio::task::yield_now().await;
                let stable_tasks =
                    self.descendant_snapshots(parent_session_id, child_session_ids)?;
                if stable_tasks == tasks {
                    return Ok(ChildAgentWaitOutcome { tasks: stable_tasks, timed_out: false });
                }
            }

            let now = Instant::now();
            if now >= deadline {
                let tasks = self.descendant_snapshots(parent_session_id, child_session_ids)?;
                return Ok(ChildAgentWaitOutcome { tasks, timed_out: true });
            }
            let remaining = deadline.saturating_duration_since(now);
            if tokio::time::timeout(remaining, changed.changed()).await.is_err() {
                let tasks = self.descendant_snapshots(parent_session_id, child_session_ids)?;
                return Ok(ChildAgentWaitOutcome { tasks, timed_out: true });
            }
        }
    }

    /// 阻塞等待指定子树进入稳定终态。
    ///
    /// 普通会话处理器运行在同步线程中，不能直接等待 Tokio `watch`。
    /// 条件变量与异步等待共享同一个 `CoordinatorState::version` 真源。
    pub fn wait_for_descendants_blocking(
        &self,
        parent_session_id: &str,
        child_session_ids: &[String],
        timeout: Duration,
    ) -> Result<ChildAgentWaitOutcome> {
        const QUIESCENCE_CONFIRMATION: Duration = Duration::from_millis(20);

        let deadline = Instant::now().checked_add(timeout).unwrap_or_else(Instant::now);
        let mut state = self.lock_state();
        loop {
            let tasks =
                descendant_snapshots_from_state(&state, parent_session_id, child_session_ids)?;
            if tasks.iter().all(|task| task.state.is_terminal()) {
                let version = state.version;
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Ok(ChildAgentWaitOutcome { tasks, timed_out: false });
                }
                let confirmation = remaining.min(QUIESCENCE_CONFIRMATION);
                let (next_state, wait_result) = self
                    .inner
                    .blocking_changed
                    .wait_timeout(state, confirmation)
                    .unwrap_or_else(|error| error.into_inner());
                state = next_state;
                if wait_result.timed_out() && state.version == version {
                    let stable_tasks = descendant_snapshots_from_state(
                        &state,
                        parent_session_id,
                        child_session_ids,
                    )?;
                    if stable_tasks == tasks {
                        return Ok(ChildAgentWaitOutcome { tasks: stable_tasks, timed_out: false });
                    }
                }
                continue;
            }

            let now = Instant::now();
            if now >= deadline {
                return Ok(ChildAgentWaitOutcome { tasks, timed_out: true });
            }
            let remaining = deadline.saturating_duration_since(now);
            let (next_state, wait_result) = self
                .inner
                .blocking_changed
                .wait_timeout(state, remaining)
                .unwrap_or_else(|error| error.into_inner());
            state = next_state;
            if wait_result.timed_out() {
                let tasks =
                    descendant_snapshots_from_state(&state, parent_session_id, child_session_ids)?;
                return Ok(ChildAgentWaitOutcome { tasks, timed_out: true });
            }
        }
    }

    #[allow(dead_code)] // 后续 plan-run 接线前先提供可复用的递归取消边界。
    pub fn cancel_descendants(
        &self,
        parent_session_id: &str,
        child_session_ids: &[String],
    ) -> Result<usize> {
        let (cancelled_count, version) = {
            let mut state = self.lock_state();
            let tasks =
                descendant_snapshots_from_state(&state, parent_session_id, child_session_ids)?;
            let mut cancellations = Vec::new();
            let mut affected_parents = HashSet::new();

            for task in tasks {
                let child_session_id = task.child_session_id;
                let cancellation = {
                    let entry = state
                        .tasks
                        .get_mut(&child_session_id)
                        .expect("recursive snapshot task should remain present");
                    if entry.snapshot.state.is_terminal() {
                        None
                    } else {
                        entry.snapshot.state = ChildAgentTaskState::Cancelled;
                        entry.snapshot.error = Some("cancelled by ancestor agent".to_string());
                        entry.snapshot.updated_ms = current_time_ms();
                        affected_parents.insert(entry.snapshot.parent_session_id.clone());
                        Some(entry.cancellation.clone())
                    }
                };
                if let Some(cancellation) = cancellation {
                    state.version = state.version.saturating_add(1);
                    let sequence = state.version;
                    state
                        .tasks
                        .get_mut(&child_session_id)
                        .expect("cancelled descendant task should remain present")
                        .sequence = sequence;
                    cancellations.push(cancellation);
                }
            }

            if cancellations.is_empty() {
                return Ok(0);
            }
            for affected_parent in affected_parents {
                prune_terminal_tasks_for_ancestors(
                    &mut state,
                    &affected_parent,
                    self.inner.max_terminal_per_parent,
                );
            }
            let cancelled_count = cancellations.len();
            for cancellation in cancellations {
                cancellation.cancel();
            }
            (cancelled_count, state.version)
        };
        self.publish_change(version);
        Ok(cancelled_count)
    }

    fn transition(
        &self,
        parent_session_id: &str,
        child_session_id: &str,
        next: ChildAgentTaskState,
        turn: Option<u64>,
        output: Option<String>,
        error: Option<String>,
    ) -> Result<bool> {
        let version = {
            let mut state = self.lock_state();
            let entry = task_for_parent_mut(&mut state, parent_session_id, child_session_id)?;
            if turn.is_some_and(|turn| turn != entry.snapshot.turn) {
                return Ok(false);
            }
            if entry.snapshot.state.is_terminal() || entry.snapshot.state == next {
                return Ok(false);
            }
            if next == ChildAgentTaskState::Queued {
                bail!("child agent task cannot transition back to queued");
            }
            entry.snapshot.state = next;
            entry.snapshot.output = output;
            entry.snapshot.error = error;
            entry.snapshot.updated_ms = current_time_ms();
            if next == ChildAgentTaskState::Running {
                entry.snapshot.started_ms = Some(entry.snapshot.updated_ms);
            }
            state.version = state.version.saturating_add(1);
            let sequence = state.version;
            state
                .tasks
                .get_mut(child_session_id)
                .expect("validated child task should remain present")
                .sequence = sequence;
            if next.is_terminal() {
                prune_terminal_tasks_for_ancestors(
                    &mut state,
                    parent_session_id,
                    self.inner.max_terminal_per_parent,
                );
            }
            state.version
        };
        self.publish_change(version);
        Ok(true)
    }

    fn publish_change(&self, version: u64) {
        self.inner.changed.send_replace(version);
        self.inner.blocking_changed.notify_all();
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, CoordinatorState> {
        self.inner.state.lock().unwrap_or_else(|error| error.into_inner())
    }
}

fn task_for_parent_mut<'a>(
    state: &'a mut CoordinatorState,
    parent_session_id: &str,
    child_session_id: &str,
) -> Result<&'a mut TaskEntry> {
    let Some(entry) = state.tasks.get_mut(child_session_id) else {
        bail!("unknown child agent task '{child_session_id}'");
    };
    if entry.snapshot.parent_session_id != parent_session_id {
        bail!(
            "child agent task '{child_session_id}' does not belong to parent '{parent_session_id}'"
        );
    }
    Ok(entry)
}

fn snapshots_from_state(
    state: &CoordinatorState,
    parent_session_id: &str,
    child_session_ids: &[String],
) -> Result<Vec<ChildAgentTaskSnapshot>> {
    if child_session_ids.is_empty() {
        let mut entries = state
            .tasks
            .values()
            .filter(|entry| entry.snapshot.parent_session_id == parent_session_id)
            .collect::<Vec<_>>();
        entries.sort_by_key(|entry| entry.sequence);
        return Ok(entries.into_iter().map(|entry| entry.snapshot.clone()).collect());
    }

    child_session_ids
        .iter()
        .map(|child_session_id| {
            let Some(entry) = state.tasks.get(child_session_id) else {
                bail!("unknown child agent task '{child_session_id}'");
            };
            if entry.snapshot.parent_session_id != parent_session_id {
                bail!(
                    "child agent task '{child_session_id}' does not belong to parent '{parent_session_id}'"
                );
            }
            Ok(entry.snapshot.clone())
        })
        .collect()
}

fn descendant_snapshots_from_state(
    state: &CoordinatorState,
    parent_session_id: &str,
    child_session_ids: &[String],
) -> Result<Vec<ChildAgentTaskSnapshot>> {
    let roots = descendant_roots(state, parent_session_id, child_session_ids)?;
    let mut snapshots = Vec::new();
    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    for child_session_id in roots {
        collect_descendants(state, &child_session_id, &mut visiting, &mut visited, &mut snapshots)?;
    }
    Ok(snapshots)
}

fn descendant_roots(
    state: &CoordinatorState,
    parent_session_id: &str,
    child_session_ids: &[String],
) -> Result<Vec<String>> {
    if child_session_ids.is_empty() {
        let mut entries = state
            .tasks
            .values()
            .filter(|entry| entry.snapshot.parent_session_id == parent_session_id)
            .collect::<Vec<_>>();
        entries.sort_by_key(|entry| entry.sequence);
        return Ok(entries
            .into_iter()
            .map(|entry| entry.snapshot.child_session_id.clone())
            .collect());
    }

    child_session_ids
        .iter()
        .map(|child_session_id| {
            let Some(entry) = state.tasks.get(child_session_id) else {
                bail!("unknown child agent task '{child_session_id}'");
            };
            if entry.snapshot.parent_session_id != parent_session_id {
                bail!(
                    "child agent task '{child_session_id}' does not belong to parent '{parent_session_id}'"
                );
            }
            Ok(child_session_id.clone())
        })
        .collect()
}

fn collect_descendants(
    state: &CoordinatorState,
    child_session_id: &str,
    visiting: &mut HashSet<String>,
    visited: &mut HashSet<String>,
    snapshots: &mut Vec<ChildAgentTaskSnapshot>,
) -> Result<()> {
    if visiting.contains(child_session_id) {
        bail!("child agent descendant cycle detected at '{child_session_id}'");
    }
    if visited.contains(child_session_id) {
        return Ok(());
    }

    let Some(entry) = state.tasks.get(child_session_id) else {
        bail!("unknown child agent task '{child_session_id}'");
    };
    visiting.insert(child_session_id.to_string());
    snapshots.push(entry.snapshot.clone());

    let mut children = state
        .tasks
        .values()
        .filter(|candidate| candidate.snapshot.parent_session_id == child_session_id)
        .collect::<Vec<_>>();
    children.sort_by_key(|candidate| candidate.sequence);
    for child in children {
        collect_descendants(state, &child.snapshot.child_session_id, visiting, visited, snapshots)?;
    }

    visiting.remove(child_session_id);
    visited.insert(child_session_id.to_string());
    Ok(())
}

fn wait_satisfied(tasks: &[ChildAgentTaskSnapshot], condition: WaitCondition) -> bool {
    if tasks.is_empty() {
        return false;
    }
    match condition {
        WaitCondition::Any => tasks.iter().any(|task| task.state.is_terminal()),
        WaitCondition::All => tasks.iter().all(|task| task.state.is_terminal()),
    }
}

fn normalized_task(task: &str) -> String {
    task.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn prune_terminal_tasks(
    state: &mut CoordinatorState,
    parent_session_id: &str,
    max_terminal_per_parent: usize,
) {
    let mut terminal = state
        .tasks
        .iter()
        .filter(|(_, entry)| {
            entry.snapshot.parent_session_id == parent_session_id
                && entry.snapshot.state.is_terminal()
        })
        .map(|(child_session_id, entry)| (child_session_id.clone(), entry.sequence))
        .collect::<Vec<_>>();
    terminal.sort_by_key(|(_, sequence)| *sequence);
    let removable = terminal
        .into_iter()
        .filter(|(child_session_id, _)| {
            task_subtree_is_terminal(state, child_session_id, &mut HashSet::new())
        })
        .collect::<Vec<_>>();
    let remove_count = removable.len().saturating_sub(max_terminal_per_parent);
    for (child_session_id, _) in removable.into_iter().take(remove_count) {
        remove_task_subtree(state, &child_session_id, &mut HashSet::new());
    }
}

fn prune_terminal_tasks_for_ancestors(
    state: &mut CoordinatorState,
    parent_session_id: &str,
    max_terminal_per_parent: usize,
) {
    let mut current_parent = Some(parent_session_id.to_string());
    let mut visited = HashSet::new();
    while let Some(parent_session_id) = current_parent {
        if !visited.insert(parent_session_id.clone()) {
            break;
        }
        current_parent = state
            .tasks
            .get(&parent_session_id)
            .map(|entry| entry.snapshot.parent_session_id.clone());
        prune_terminal_tasks(state, &parent_session_id, max_terminal_per_parent);
    }
}

fn task_subtree_is_terminal(
    state: &CoordinatorState,
    child_session_id: &str,
    visiting: &mut HashSet<String>,
) -> bool {
    if !visiting.insert(child_session_id.to_string()) {
        return false;
    }
    let Some(entry) = state.tasks.get(child_session_id) else {
        visiting.remove(child_session_id);
        return true;
    };
    if entry.scoped || !entry.snapshot.state.is_terminal() {
        visiting.remove(child_session_id);
        return false;
    }
    let terminal = state
        .tasks
        .values()
        .filter(|candidate| candidate.snapshot.parent_session_id == child_session_id)
        .all(|child| task_subtree_is_terminal(state, &child.snapshot.child_session_id, visiting));
    visiting.remove(child_session_id);
    terminal
}

fn remove_task_subtree(
    state: &mut CoordinatorState,
    child_session_id: &str,
    visited: &mut HashSet<String>,
) {
    if !visited.insert(child_session_id.to_string()) {
        return;
    }
    let children = state
        .tasks
        .values()
        .filter(|candidate| candidate.snapshot.parent_session_id == child_session_id)
        .map(|candidate| candidate.snapshot.child_session_id.clone())
        .collect::<Vec<_>>();
    for child in children {
        remove_task_subtree(state, &child, visited);
    }
    state.tasks.remove(child_session_id);
    state.mailboxes.remove(child_session_id);
    state.continuations.remove(child_session_id);
}

fn current_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "continuation_tests.rs"]
mod continuation_tests;
#[cfg(test)]
#[path = "coordinator_tests.rs"]
mod coordinator_tests;
