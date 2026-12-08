//! Scheduler-owned worktree operations. The host retains the scheduler store and claims.
use crate::context::WorktreeBindingState;
use std::sync::Arc;

pub trait RunWorktreePort: Send + Sync {
    fn move_workflow_step(&self, return_to_previous: bool) -> anyhow::Result<serde_json::Value>;
    fn validate(&self) -> anyhow::Result<()>;
    fn claim_directory(&self, directory: &str) -> anyhow::Result<()>;
    fn retain_unconfirmed(&self) -> anyhow::Result<()>;
    fn release_directories(&self) -> anyhow::Result<()>;
    fn record(&self, binding: &WorktreeBindingState, action: &str) -> anyhow::Result<()>;
}

#[derive(Clone)]
pub struct RunWorktreeOwner {
    port: Arc<dyn RunWorktreePort>,
    step_authority: StepAuthority,
    workflow_run: bool,
}

#[derive(Clone)]
enum StepAuthority {
    Inherited,
    Disabled,
    Finalization {
        session: String,
        return_only: bool,
        cancellation: tokio_util::sync::CancellationToken,
        moved: Arc<std::sync::atomic::AtomicBool>,
    },
}
impl RunWorktreeOwner {
    pub fn new(owner: impl RunWorktreePort + 'static) -> Self {
        Self { port: Arc::new(owner), step_authority: StepAuthority::Inherited, workflow_run: false }
    }

    pub fn for_workflow_run(mut self) -> Self {
        self.workflow_run = true;
        self
    }

    pub fn can_mount_workflow_mcp(&self, session: &str) -> bool {
        self.workflow_run && self.can_move_workflow_step(session)
    }

    pub fn without_step_actions(mut self) -> Self {
        self.step_authority = StepAuthority::Disabled;
        self
    }

    pub fn for_step_finalization(
        mut self,
        session: String,
        return_only: bool,
        cancellation: tokio_util::sync::CancellationToken,
        moved: Arc<std::sync::atomic::AtomicBool>,
    ) -> Self {
        self.step_authority =
            StepAuthority::Finalization { session, return_only, cancellation, moved };
        self
    }

    pub fn can_move_workflow_step(&self, session: &str) -> bool {
        match &self.step_authority {
            StepAuthority::Inherited => true,
            StepAuthority::Disabled => false,
            StepAuthority::Finalization { session: owner, cancellation, .. } => {
                owner == session && !cancellation.is_cancelled()
            }
        }
    }

    pub fn move_workflow_step(
        &self,
        session: &str,
        return_to_previous: bool,
    ) -> anyhow::Result<serde_json::Value> {
        anyhow::ensure!(
            self.can_move_workflow_step(session),
            "workflow action is outside the scheduler finalization session"
        );
        if let StepAuthority::Finalization { return_only, moved, .. } = &self.step_authority {
            anyhow::ensure!(
                !return_only || return_to_previous,
                "an incomplete plan cannot complete its workflow step"
            );
            anyhow::ensure!(
                !moved.load(std::sync::atomic::Ordering::Acquire),
                "workflow step already moved"
            );
            let result = self.port.move_workflow_step(return_to_previous)?;
            moved.store(true, std::sync::atomic::Ordering::Release);
            return Ok(result);
        }
        self.port.move_workflow_step(return_to_previous)
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        self.port.validate()
    }
    pub fn claim_directory(&self, directory: &str) -> anyhow::Result<()> {
        self.port.claim_directory(directory)
    }
    pub fn retain_unconfirmed(&self) -> anyhow::Result<()> {
        self.port.retain_unconfirmed()
    }
    pub fn release_directories(&self) -> anyhow::Result<()> {
        self.port.release_directories()
    }
    pub fn record(&self, binding: &WorktreeBindingState, action: &str) -> anyhow::Result<()> {
        self.port.record(binding, action)
    }
}
