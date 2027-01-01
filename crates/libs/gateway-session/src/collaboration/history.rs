use crate::CollaborationRunPage;
use gateway_resumable_stream::{CollaborationScope, global_stream_store};
use gateway_types::ApiError;
use session_info::Info;
use session_store::{CollaborationCursor, SessionStore};
pub(super) use vw_api_session::CollaborationStatus as Status;
use vw_api_session::{
    CollaborationAction as Action, CollaborationAttempt, CollaborationDelta, CollaborationRun,
    CollaborationSnapshot,
};
use vw_api_transport::ProjectScope;

#[derive(serde::Serialize)]
pub struct CollaborationDetail {
    #[serde(flatten)]
    pub snapshot: CollaborationSnapshot,
    pub recent_events: Vec<CollaborationDelta>,
    pub stop_requested: bool,
}

pub(super) fn parse_cursor(value: &str) -> Result<CollaborationCursor, ApiError> {
    let invalid = || ApiError::bad_request("invalid_input");
    let (ms, id) = value.split_once(':').ok_or_else(invalid)?;
    let created_at_ms = ms.parse::<u64>().map_err(|_| invalid())?;
    if id.trim().is_empty() || created_at_ms > i64::MAX as u64 {
        return Err(invalid());
    }
    Ok(CollaborationCursor { created_at_ms, run_id: id.into() })
}

pub(super) fn active(status: Status) -> bool {
    matches!(status, Status::Accepted | Status::Running)
}

pub(super) fn can_stop(status: Status, archived: bool, pending: Option<bool>) -> bool {
    active(status) && !archived && pending == Some(false)
}

fn denied() -> ApiError {
    ApiError::not_found("denied")
}
fn storage(_: anyhow::Error) -> ApiError {
    ApiError::internal("collaboration history unavailable")
}

pub struct History {
    store: SessionStore,
    scope: ProjectScope,
    directory: String,
    streams: CollaborationScope,
}

impl History {
    /// The host resolves the project from authenticated project membership.
    pub fn new(scope: ProjectScope, directory: String) -> Result<Self, ApiError> {
        let streams =
            CollaborationScope::new(scope.clone(), scope.user_id().as_ref()).ok_or_else(denied)?;
        Ok(Self {
            store: session_store::ui_store::runtime_session_store().map_err(storage)?,
            scope,
            directory,
            streams,
        })
    }

    fn principal(&self) -> &str {
        self.scope.user_id().as_ref()
    }

    fn session(&self, id: &str) -> Result<Option<Info>, ApiError> {
        Ok(self.store.load_agent_session(&self.scope, id).map_err(storage)?.filter(|info| {
            info.id == id
                && info.project_id == self.scope.project_id().as_ref()
                && info.directory == self.directory
                && !info.is_first_response_pending()
        }))
    }

    fn parent(&self, id: &str) -> Result<Option<Info>, ApiError> {
        Ok(self.session(id)?.filter(Info::is_user_navigable))
    }

    pub fn stop_pending(&self, request_id: &str, parent: Option<&str>) -> Result<bool, ApiError> {
        if let Some(id) = parent {
            let info = self.parent(id)?.ok_or_else(denied)?;
            if info.time.archived.is_some() || info.is_visible_task() {
                return Err(denied());
            }
        }
        Ok(global_stream_store().cancel_pending_collaboration(&self.streams, request_id, parent))
    }

    fn pending(&self, run: &CollaborationRun) -> Option<bool> {
        if !active(run.status) {
            return None;
        }
        global_stream_store()
            .subscribe_collaboration(&self.streams, &run.request_id, &run.parent_session_id, 0)
            .ok()?
            .pending_cancellation()
    }

    fn actions(&self, run: &mut CollaborationRun, parent: &Info) -> Option<bool> {
        let pending = self.pending(run);
        run.actions = vec![Action::ViewDetails];
        if can_stop(run.status, parent.time.archived.is_some(), pending) {
            run.actions.push(Action::Stop);
        }
        pending
    }

    pub fn list(
        &self,
        parent: Option<&str>,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<CollaborationRunPage, ApiError> {
        if !(1..=100).contains(&limit) {
            return Err(ApiError::bad_request("invalid_input"));
        }
        let mut before = cursor.map(parse_cursor).transpose()?;
        let bound = parent.map(|id| self.parent(id)?.ok_or_else(denied)).transpose()?;
        let mut runs = Vec::new();
        // The project can have multiple sandboxes. Never expose a skipped row's key.
        loop {
            let batch = self
                .store
                .list_collaboration_runs(
                    &self.scope,
                    self.principal(),
                    parent,
                    None,
                    before.as_ref(),
                    100,
                )
                .map_err(storage)?;
            let more = batch.len() == 100;
            for mut run in batch {
                before = Some(CollaborationCursor {
                    created_at_ms: run.created_at_ms,
                    run_id: run.run_id.clone(),
                });
                let info = match &bound {
                    Some(info) if info.id == run.parent_session_id => info.clone(),
                    Some(_) => continue,
                    None => match self.parent(&run.parent_session_id)? {
                        Some(info) => info,
                        None => continue,
                    },
                };
                if runs.len() == limit {
                    let last: &CollaborationRun = runs.last().unwrap();
                    return Ok(CollaborationRunPage {
                        next_cursor: Some(format!("{}:{}", last.created_at_ms, last.run_id)),
                        runs,
                    });
                }
                self.actions(&mut run, &info);
                runs.push(run);
            }
            if !more {
                return Ok(CollaborationRunPage { runs, next_cursor: None });
            }
        }
    }

    fn project_attempt(&self, parent: &Info, a: &mut CollaborationAttempt) -> Result<(), ApiError> {
        a.actions.clear();
        if !a.evidence_refs.is_empty() {
            a.actions.push(Action::ViewEvidence);
        }
        if let Some(id) = a.child_session_id.as_deref() {
            // Controlled turns create direct AgentTool children. A copied ID or
            // a fork cannot provide a navigation capability.
            if id != parent.id
                && self.session(id)?.is_some_and(|child| {
                    child.is_agent_tool() && child.parent_id.as_deref() == Some(parent.id.as_str())
                })
            {
                a.actions.push(Action::OpenSession);
            } else {
                a.child_session_id = None;
            }
        }
        Ok(())
    }

    pub fn detail(
        &self,
        parent_id: &str,
        id: &str,
        expected_seq: Option<u64>,
    ) -> Result<CollaborationDetail, ApiError> {
        let parent = self.parent(parent_id)?.ok_or_else(denied)?;
        let mut snapshot = self
            .store
            .load_collaboration_snapshot(&self.scope, self.principal(), parent_id, id)
            .map_err(storage)?
            .filter(|s| s.run.parent_session_id == parent_id && s.run.run_id == id)
            .ok_or_else(denied)?;
        let run = &mut snapshot.run;
        let pending = self.actions(run, &parent);
        if let Some(seq) = expected_seq
            && active(run.status)
        {
            if parent.time.archived.is_some() {
                return Err(ApiError::conflict("conflict"));
            }
            if pending != Some(true) {
                if seq != run.seq {
                    return Err(ApiError::conflict("stale_version"));
                }
                if pending.is_none()
                    || !global_stream_store().cancel_collaboration(
                        &self.streams,
                        &run.request_id,
                        parent_id,
                    )
                {
                    return Err(ApiError::conflict("ownership_lost"));
                }
                // A synchronous cancellation callback may already have committed.
                return self.detail(parent_id, id, None);
            }
        }
        let mut recent_events = self
            .store
            .recent_collaboration_events(&self.scope, self.principal(), run)
            .map_err(storage)?;
        for event in &mut recent_events {
            if event.run.parent_session_id != parent_id
                || event.run.run_id != id
                || event.run.parent_message_id != run.parent_message_id
                || event.run.request_id != run.request_id
            {
                return Err(denied());
            }
            event.run.actions.clear();
            for a in &mut event.changed_attempts {
                self.project_attempt(&parent, a)?;
            }
        }
        for a in &mut snapshot.attempts {
            self.project_attempt(&parent, a)?;
        }
        Ok(CollaborationDetail { snapshot, recent_events, stop_requested: pending == Some(true) })
    }
}
