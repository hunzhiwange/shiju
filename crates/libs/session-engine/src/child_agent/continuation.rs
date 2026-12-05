//! 同一存活运行时的串行续派入口。重启后不从磁盘推断权限。
use super::{ChildAgentCoordinator, ChildAgentFollowup, ChildAgentTaskState};
use anyhow::{Result, bail};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::mpsc;

pub use vw_api_session::session::MAX_SUBAGENT_FOLLOWUP_BYTES as MAX_FOLLOWUP_BYTES;

/// The live queue owns this preview until the turn finishes or is discarded.
pub struct PendingFollowupMessage {
    child: String,
    preview_id: String,
    prompt: String,
    live: AtomicBool,
    user_message_ids: Mutex<Vec<String>>,
}

impl std::fmt::Debug for PendingFollowupMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingFollowupMessage").finish_non_exhaustive()
    }
}

impl PendingFollowupMessage {
    pub fn preview_id(&self) -> &str {
        &self.preview_id
    }

    pub fn prompt(&self) -> &str {
        &self.prompt
    }

    pub fn is_in_history(&self, stored_ids: &[Option<String>]) -> bool {
        self.user_message_ids
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .any(|id| stored_ids.iter().flatten().any(|stored| stored == id))
    }
}

struct FollowupPreview(Arc<PendingFollowupMessage>);

impl Drop for FollowupPreview {
    fn drop(&mut self) {
        self.0.live.store(false, Ordering::Release);
    }
}

tokio::task_local! {
    static FOLLOWUP_MESSAGE: Arc<PendingFollowupMessage>;
}

/// Associate the actual storage ID with the authorized child turn before persistence.
pub fn record_followup_user_message(child: &str, user_id: &str) {
    let _ = FOLLOWUP_MESSAGE.try_with(|message| {
        if message.child == child {
            message
                .user_message_ids
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(user_id.to_owned());
        }
    });
}

pub fn followup_preview_id(child: &str, user_id: &str) -> Option<String> {
    FOLLOWUP_MESSAGE.try_with(|message| {
        if message.child != child {
            return None;
        }
        let user_ids = message.user_message_ids.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        (user_ids.first().map(String::as_str) == Some(user_id)).then(|| message.preview_id.clone())
    }).ok().flatten()
}

impl ChildAgentCoordinator {
    pub fn attach_continuation(&self, child: &str) -> mpsc::Receiver<ChildAgentFollowup> {
        let (sender, receiver) = mpsc::channel(128);
        self.lock_state().continuations.insert(child.into(), sender);
        receiver
    }

    pub fn followup_task(
        &self,
        parent: &str,
        child: &str,
        mut input: ChildAgentFollowup,
    ) -> Result<()> {
        if input.prompt.trim().is_empty() || input.prompt.len() > MAX_FOLLOWUP_BYTES {
            bail!("followup task must contain 1..65536 bytes");
        }
        let mut state = self.lock_state();
        let super::CoordinatorState { tasks, continuations, .. } = &mut *state;
        let entry = tasks.get_mut(child).ok_or_else(|| anyhow::anyhow!("unknown child agent"))?;
        if entry.snapshot.parent_session_id != parent {
            bail!("followup target does not belong to parent");
        }
        if entry.cancellation.is_cancelled() {
            bail!("followup target was cancelled");
        }
        let slot = continuations
            .get(child)
            .ok_or_else(|| {
                anyhow::anyhow!("target runtime absent; effective permissions cannot be restored")
            })?
            .try_reserve()
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => anyhow::anyhow!("followup queue is full"),
                mpsc::error::TrySendError::Closed(_) => anyhow::anyhow!("target runtime is closed"),
            })?;
        let preview = FollowupPreview(Arc::new(PendingFollowupMessage {
            child: child.into(),
            preview_id: format!("pending-{}", uuid::Uuid::new_v4()),
            prompt: input.prompt.clone(),
            live: AtomicBool::new(true),
            user_message_ids: Mutex::default(),
        }));
        let pending = Arc::downgrade(&preview.0);
        let scope = input.scope.take();
        input.scope = Some(Box::new(move |turn| {
            let turn = match scope {
                Some(scope) => scope(turn),
                None => turn,
            };
            Box::pin(async move {
                let message = preview.0.clone();
                let _preview = preview;
                FOLLOWUP_MESSAGE.scope(message, turn).await
            })
        }));
        let previews = &mut entry.pending_followups;
        previews.retain(|preview| preview.strong_count() > 0);
        previews.push(pending);
        slot.send(input);
        Ok(())
    }

    pub fn pending_followup_messages(
        &self,
        parent: &str,
        child: &str,
    ) -> Vec<Arc<PendingFollowupMessage>> {
        let state = self.lock_state();
        let Some(entry) = state.tasks.get(child).filter(|entry| {
            entry.snapshot.parent_session_id == parent && !entry.cancellation.is_cancelled()
        }) else {
            return Vec::new();
        };
        entry
            .pending_followups
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|preview| preview.live.load(Ordering::Acquire))
            .collect()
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
