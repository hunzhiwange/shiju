//! One projection per authorized run. Feed only decoded gateway events and
//! history snapshots. Transcript text and transport cursors are not inputs.
use std::collections::{BTreeMap, HashSet};
use vw_api_session::{
    CollaborationAction as Action, CollaborationAttempt as Attempt, CollaborationDelta,
    CollaborationRun, CollaborationSnapshot, CollaborationStatus as Status,
};

#[cfg(test)]
#[path = "collaboration_view_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollaborationUpdate {
    Ignored,
    Applied,
    Buffered,
    RequestSnapshot,
}
use CollaborationUpdate::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollaborationSync {
    Current,
    Waiting,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollaborationDetail<'a> {
    ChildSession(&'a str),
    Step { turn: Option<u64> },
}

/// Keep this in the window, separate from shared run facts.
#[derive(Clone, Default)]
pub struct CollaborationExpansion(HashSet<(String, String, u64)>);

impl CollaborationExpansion {
    pub fn contains(&self, run: &str, step: &str, attempt: u64) -> bool {
        self.0.contains(&(run.into(), step.into(), attempt))
    }

    pub fn set(&mut self, run: &str, step: &str, attempt: u64, expanded: bool) {
        let key = (run.into(), step.into(), attempt);
        if expanded {
            self.0.insert(key);
        } else {
            self.0.remove(&key);
        }
    }
}

/// Bound to the first (parent session, message, request, run) even when
/// the first event is out of order. Only contiguous facts are exposed.
#[derive(Clone, Default)]
pub struct CollaborationView {
    committed: Option<CollaborationSnapshot>,
    positions: BTreeMap<(String, u64), usize>,
    pending: BTreeMap<u64, CollaborationDelta>,
    failed: bool,
}

fn closed(status: Status) -> bool {
    matches!(
        status,
        Status::Succeeded
            | Status::Failed
            | Status::Blocked
            | Status::Cancelled
            | Status::Interrupted
    )
}

pub fn collaboration_can_stop(run: &CollaborationRun) -> bool {
    matches!(run.status, Status::Accepted | Status::Running) && run.actions.contains(&Action::Stop)
}

impl CollaborationView {
    pub fn snapshot(&self) -> Option<&CollaborationSnapshot> {
        self.committed.as_ref()
    }

    pub fn seq(&self) -> u64 {
        self.snapshot().map_or(0, |s| s.run.seq)
    }

    pub fn sync(&self) -> CollaborationSync {
        if self.failed {
            CollaborationSync::Failed
        } else if self.pending.is_empty() {
            CollaborationSync::Current
        } else {
            CollaborationSync::Waiting
        }
    }

    /// Call on a failed detail fetch or exhausted recovery. A fresh snapshot
    /// is required before accepting more stream events.
    pub fn sync_failed(&mut self) {
        self.failed = true;
    }

    pub fn terminal(&self) -> Option<Status> {
        self.snapshot().map(|s| s.run.status).filter(|s| closed(*s))
    }

    pub fn nodes(&self) -> &[Attempt] {
        self.snapshot().map_or(&[], |s| s.attempts.as_slice())
    }

    pub fn node(&self, step: &str, attempt: u64) -> Option<&Attempt> {
        let index = self.positions.get(&(step.to_owned(), attempt))?;
        self.nodes().get(*index)
    }

    pub fn current(&self) -> impl Iterator<Item = &Attempt> {
        self.nodes()
            .iter()
            .filter(move |n| self.terminal().is_none() && n.status == Status::Running)
    }

    pub fn actions(&self) -> Vec<Action> {
        self.available(self.snapshot().map_or(&[], |s| s.run.actions.as_slice()))
    }

    fn available(&self, actions: &[Action]) -> Vec<Action> {
        actions
            .iter()
            .copied()
            .filter(|a| {
                self.sync() == CollaborationSync::Current
                    && (*a != Action::Stop
                        || self.snapshot().is_some_and(|s| collaboration_can_stop(&s.run)))
            })
            .collect()
    }

    pub fn node_actions(&self, step: &str, attempt: u64) -> Vec<Action> {
        self.node(step, attempt).map_or_else(Vec::new, |n| self.available(&n.actions))
    }

    pub fn detail(&self, step: &str, attempt: u64) -> Option<CollaborationDetail<'_>> {
        let node = self.node(step, attempt)?;
        let actions = self.available(&node.actions);
        if actions.contains(&Action::OpenSession)
            && let Some(child) = node.child_session_id.as_deref().filter(|id| !id.trim().is_empty())
        {
            return Some(CollaborationDetail::ChildSession(child));
        }
        actions
            .contains(&Action::ViewDetails)
            .then_some(CollaborationDetail::Step { turn: node.turn })
    }

    fn accepts(&self, run: &CollaborationRun) -> bool {
        if run.seq <= self.seq() || self.terminal().is_some() {
            return false;
        }
        let identity = self
            .snapshot()
            .map(|s| &s.run)
            .or_else(|| self.pending.values().next().map(|d| &d.run));
        identity.is_none_or(|old| {
            old.parent_session_id == run.parent_session_id
                && old.parent_message_id == run.parent_message_id
                && old.request_id == run.request_id
                && old.run_id == run.run_id
        }) && self.snapshot().is_none_or(|s| run.plan_version >= s.run.plan_version)
    }

    pub fn apply_delta(&mut self, delta: CollaborationDelta) -> CollaborationUpdate {
        if self.failed || !self.accepts(&delta.run) || self.pending.contains_key(&delta.run.seq) {
            return Ignored;
        }
        let waiting = !self.pending.is_empty();
        let seq = self.seq();
        self.pending.insert(delta.run.seq, delta);
        self.drain();
        if self.pending.is_empty() {
            Applied
        } else if !waiting {
            RequestSnapshot
        } else if self.seq() > seq {
            Applied
        } else {
            Buffered
        }
    }

    pub fn apply_snapshot(&mut self, snapshot: CollaborationSnapshot) -> CollaborationUpdate {
        if !self.accepts(&snapshot.run) {
            return Ignored;
        }
        // Persisted attempts are append-only, in dispatch order. A partial
        // history page must never erase attempts or reopen a closed node.
        if self.nodes().iter().enumerate().any(|(i, old)| {
            snapshot.attempts.get(i).is_none_or(|n| {
                n.step_id != old.step_id || n.attempt != old.attempt || !can_replace(old, n)
            })
        }) {
            return Ignored;
        }
        let positions: BTreeMap<_, _> = snapshot
            .attempts
            .iter()
            .enumerate()
            .map(|(i, n)| ((n.step_id.clone(), n.attempt), i))
            .collect();
        if positions.len() != snapshot.attempts.len() {
            return Ignored;
        }
        self.positions = positions;
        self.pending.retain(|seq, _| *seq > snapshot.run.seq);
        self.committed = Some(snapshot);
        self.failed = false;
        self.drain();
        if self.pending.is_empty() { Applied } else { RequestSnapshot }
    }

    fn drain(&mut self) {
        while let Some((&seq, delta)) = self.pending.first_key_value() {
            if self.terminal().is_some() {
                self.pending.clear();
                break;
            }
            if self.seq().checked_add(1) != Some(seq) {
                break;
            }
            if !self.accepts(&delta.run)
                || delta.changed_attempts.iter().any(|n| {
                    self.node(&n.step_id, n.attempt).is_some_and(|old| !can_replace(old, n))
                })
            {
                // Keep the gap until a snapshot covers this sequence.
                break;
            }
            let (_, delta) = self.pending.pop_first().unwrap();
            let snapshot = self.committed.get_or_insert_with(|| CollaborationSnapshot {
                run: delta.run.clone(),
                attempts: Vec::new(),
            });
            snapshot.run = delta.run;
            for node in delta.changed_attempts {
                let index = *self
                    .positions
                    .entry((node.step_id.clone(), node.attempt))
                    .or_insert(snapshot.attempts.len());
                if index == snapshot.attempts.len() {
                    snapshot.attempts.push(node);
                } else {
                    snapshot.attempts[index] = node;
                }
            }
        }
    }
}

fn can_replace(old: &Attempt, next: &Attempt) -> bool {
    old.version == next.version
        && (!(closed(old.status) || old.status == Status::Returned) || old.status == next.status)
}

/// One authorized parent session. Index messages only once a run has
/// committed facts, even if several runs belong to the same message.
#[derive(Clone)]
pub struct CollaborationHistory {
    session_id: String,
    runs: BTreeMap<String, CollaborationView>,
    messages: BTreeMap<String, Vec<String>>,
}

impl CollaborationHistory {
    pub fn new(session_id: impl Into<String>) -> Self {
        Self { session_id: session_id.into(), runs: BTreeMap::new(), messages: BTreeMap::new() }
    }

    pub fn run(&self, id: &str) -> Option<&CollaborationView> {
        self.runs.get(id)
    }

    pub fn for_message(&self, message: &str) -> impl Iterator<Item = &CollaborationView> {
        self.messages.get(message).into_iter().flatten().filter_map(move |id| self.run(id))
    }

    pub fn sync_failed(&mut self, id: &str) {
        if let Some(view) = self.runs.get_mut(id) {
            view.sync_failed();
        }
    }

    pub fn apply_delta(&mut self, delta: CollaborationDelta) -> CollaborationUpdate {
        if delta.run.parent_session_id != self.session_id {
            return Ignored;
        }
        self.update(delta.run.run_id.clone(), |view| view.apply_delta(delta))
    }

    pub fn apply_snapshot(&mut self, snapshot: CollaborationSnapshot) -> CollaborationUpdate {
        if snapshot.run.parent_session_id != self.session_id {
            return Ignored;
        }
        self.update(snapshot.run.run_id.clone(), |view| view.apply_snapshot(snapshot))
    }

    fn update(
        &mut self,
        id: String,
        apply: impl FnOnce(&mut CollaborationView) -> CollaborationUpdate,
    ) -> CollaborationUpdate {
        let view = self.runs.entry(id.clone()).or_default();
        let new = view.snapshot().is_none();
        let result = apply(view);
        if new && let Some(snapshot) = view.snapshot() {
            self.messages.entry(snapshot.run.parent_message_id.clone()).or_default().push(id);
        }
        result
    }
}

pub fn collaboration_step_label(node: &Attempt) -> Option<&'static str> {
    use vw_api_session::CollaborationPhase as Phase;
    match (node.status, node.phase) {
        (Status::Running, _) if node.awaiting_approval => Some("awaiting_approval"),
        (Status::Succeeded, Phase::Revise) => Some("revised"),
        _ => None,
    }
}

/// Mirror the gateway's same-version coverage using only public, committed
/// attempts. Neither a summary nor a successful run is an acceptance report.
pub fn collaboration_delivery(snapshot: &CollaborationSnapshot) -> Option<&'static str> {
    use vw_api_session::CollaborationPhase as Phase;
    if snapshot.run.status != Status::Succeeded || snapshot.run.error.is_some() {
        return None;
    }
    let mut covered = HashSet::new();
    let mut implemented = false;
    let mut verified = false;
    let mut complete = true;
    for n in snapshot.attempts.iter().rev() {
        let success = n.status == Status::Succeeded && n.error.is_none();
        let evidence = success && n.evidence_refs.iter().any(|r| !r.trim().is_empty());
        let pinned = covered.contains(&(n.step_id.as_str(), n.attempt, n.version));
        if n.phase == Phase::Implement {
            implemented |= success;
            complete &= evidence && pinned;
        }
        if n.phase == Phase::Verify {
            verified |= evidence;
            complete &= evidence;
        }
        if success && (pinned || (n.phase == Phase::Verify && evidence)) {
            covered.extend(
                n.dependencies
                    .iter()
                    .filter(|d| d.version == n.version)
                    .map(|d| (d.step_id.as_str(), d.attempt, d.version)),
            );
        }
    }
    if verified && complete {
        Some("verified")
    } else {
        implemented.then_some("implemented_unverified")
    }
}

pub fn collaboration_error_code(error: vw_api_session::CollaborationError) -> String {
    serde_json::to_value(error)
        .expect("public collaboration error")
        .as_str()
        .expect("snake_case unit variant")
        .to_owned()
}

pub fn collaboration_line(value: &str) -> String {
    value.replace(
        |c: char| {
            c.is_control()
                || matches!(c,'\u{2028}'|'\u{2029}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        },
        " ",
    )
}

/// Only accept the gateway's typed business codes, never arbitrary response text.
pub fn collaboration_stream_reason(raw: &str) -> String {
    use vw_api_session::CollaborationError;
    let Some(response) = raw.strip_prefix("gateway stream failed: ") else {
        return serde_json::from_value::<CollaborationError>(serde_json::Value::String(raw.into()))
            .map(collaboration_error_code)
            .unwrap_or_else(|_| "rejected".into());
    };
    if let Some(code) = response
        .find('{')
        .and_then(|i| serde_json::from_str::<serde_json::Value>(&response[i..]).ok())
        .and_then(|v| serde_json::from_value::<CollaborationError>(v["error"].clone()).ok())
    {
        return collaboration_error_code(code);
    }
    match response.split_whitespace().next() {
        Some("401" | "403") => "denied",
        Some("400") => "invalid_input",
        Some("409") => "conflict",
        Some("404" | "405") => "insufficient_capability",
        Some("502" | "503" | "504") => "gateway_unavailable",
        _ => "rejected",
    }
    .into()
}
