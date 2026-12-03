//! 同一存活运行时的串行续派入口。重启后不从磁盘推断权限。
use super::{ChildAgentCoordinator, ChildAgentTaskState};
use anyhow::{Result, bail};
use tokio::sync::mpsc;

pub use vw_api_session::session::MAX_SUBAGENT_FOLLOWUP_BYTES as MAX_FOLLOWUP_BYTES;

impl ChildAgentCoordinator {
    pub fn attach_continuation(&self, child: &str) -> mpsc::Receiver<String> {
        let (sender, receiver) = mpsc::channel(128);
        self.lock_state().continuations.insert(child.into(), sender);
        receiver
    }

    pub fn followup_task(&self, parent: &str, child: &str, prompt: String) -> Result<()> {
        if prompt.trim().is_empty() || prompt.len() > MAX_FOLLOWUP_BYTES {
            bail!("followup task must contain 1..65536 bytes");
        }
        let state = self.lock_state();
        let entry = state.tasks.get(child).ok_or_else(|| anyhow::anyhow!("unknown child agent"))?;
        if entry.snapshot.parent_session_id != parent {
            bail!("followup target does not belong to parent");
        }
        if entry.cancellation.is_cancelled() {
            bail!("followup target was cancelled");
        }
        state
            .continuations
            .get(child)
            .ok_or_else(|| {
                anyhow::anyhow!("target runtime absent; effective permissions cannot be restored")
            })?
            .try_send(prompt)
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => anyhow::anyhow!("followup queue is full"),
                mpsc::error::TrySendError::Closed(_) => anyhow::anyhow!("target runtime is closed"),
            })
    }

    /// Return the current turn and its capabilities for a previously authorized child.
    pub fn interaction(&self, parent: &str, child: &str) -> Option<(u64, bool, bool)> {
        let state = self.lock_state();
        let entry = state.tasks.get(child)?;
        if entry.snapshot.parent_session_id != parent {
            return None;
        }
        let live = !entry.cancellation.is_cancelled()
            && state.continuations.get(child).is_some_and(|sender| !sender.is_closed());
        let can_interrupt =
            live && !entry.snapshot.state.is_terminal() && !entry.turn_cancellation.is_cancelled();
        Some((entry.snapshot.turn, live, can_interrupt))
    }

    /// Cancel only the expected turn. The child keeps its delegated runtime for later turns.
    pub fn interrupt_turn(&self, parent: &str, child: &str, expected_turn: u64) -> Result<bool> {
        let state = self.lock_state();
        let Some(entry) = state.tasks.get(child) else {
            return Ok(false);
        };
        if entry.snapshot.parent_session_id != parent {
            bail!("interrupt target does not belong to parent");
        }
        if entry.snapshot.turn != expected_turn
            || entry.snapshot.state.is_terminal()
            || entry.turn_cancellation.is_cancelled()
            || state.continuations.get(child).is_none_or(mpsc::Sender::is_closed)
        {
            return Ok(false);
        }
        entry.turn_cancellation.cancel();
        Ok(true)
    }

    pub fn finish_interrupted_turn(&self, parent: &str, child: &str, turn: u64) -> Result<bool> {
        self.transition(
            parent,
            child,
            ChildAgentTaskState::Cancelled,
            Some(turn),
            None,
            Some("interrupted by user".to_string()),
        )
    }

    pub fn turn_cancellation(&self, child: &str) -> Result<tokio_util::sync::CancellationToken> {
        self.lock_state()
            .tasks
            .get(child)
            .map(|entry| entry.turn_cancellation.clone())
            .ok_or_else(|| anyhow::anyhow!("unknown child agent"))
    }

    pub fn begin_followup(&self, parent: &str, child: &str, prompt: &str) -> Result<()> {
        let version = {
            let mut state = self.lock_state();
            let entry = super::task_for_parent_mut(&mut state, parent, child)?;
            if entry.cancellation.is_cancelled() {
                bail!("followup target was cancelled");
            }
            if !entry.snapshot.state.is_terminal() {
                bail!("previous child turn is still active");
            }
            entry.turn_cancellation.cancel();
            entry.turn_cancellation = entry.cancellation.child_token();
            entry.snapshot.turn = entry
                .snapshot
                .turn
                .checked_add(1)
                .ok_or_else(|| anyhow::anyhow!("child turn exhausted"))?;
            entry.snapshot.task = prompt.into();
            entry.snapshot.state = ChildAgentTaskState::Running;
            entry.snapshot.output = None;
            entry.snapshot.error = None;
            entry.snapshot.updated_ms = super::current_time_ms();
            entry.snapshot.started_ms = Some(entry.snapshot.updated_ms);
            state.version += 1;
            state.version
        };
        self.publish_change(version);
        Ok(())
    }
}
