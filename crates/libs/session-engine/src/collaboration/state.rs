use vw_api_session::{
    CollaborationDependency as Key, CollaborationError as Error, CollaborationPhase as Phase,
    CollaborationStatus as Status,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// Version identifies the input. A revision produces the next version.
    pub key: Key,
    pub phase: Phase,
    pub dependencies: Vec<Key>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Queued,
    Running,
    AwaitingApproval,
    Returned,
    Succeeded,
    Failed,
    Blocked,
    Cancelled,
    Interrupted,
}

impl State {
    fn active(self) -> bool {
        matches!(self, Self::Running | Self::AwaitingApproval)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewResult {
    Passed,
    ChangesRequested,
    Inconclusive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Passed,
    Failed,
    Unknown,
}

/// Opaque evidence references resolved by the host, never model text or raw tool output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Delivery {
    Plan(String),
    Report(String),
    Review { result: ReviewResult, report: String },
    Revision { version: u64, original: String, artifact: String },
    Execution { report: String, artifacts: Vec<String> },
    Verification { result: Verdict, evidence: String },
    Summary(String),
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Scheduler,
    Runtime,
    Approval,
    ModelText,
    ToolOutput,
}

/// Host-only inputs. Start comes from the scheduler, approval decisions from the
/// approval service and terminal events from the owned run. Never deserialize
/// these from chat, tool responses or replayed public snapshots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Start,
    AwaitApproval,
    Approved,
    Denied,
    ApprovalTimeout,
    Completed(Delivery),
    Failed,
    Interrupted(Vec<String>),
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Launch(Key),
    Stop(Key),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Transition {
    pub changes: Vec<(Key, State)>,
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Evidence {
    pub deliveries: Vec<(Key, Delivery)>,
    pub partial: Vec<(Key, Vec<String>)>,
    pub verified: bool,
    pub trial_ready: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Node {
    step: Step,
    state: State,
    delivery: Option<Delivery>,
    partial: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    nodes: Vec<Node>,
    status: Status,
    error: Option<Error>,
}

impl Machine {
    /// Explicit order. Repeated agents must still have distinct step IDs.
    pub fn linear(mut steps: Vec<Step>) -> Result<Self, Error> {
        let mut previous = None;
        for step in &mut steps {
            if !step.dependencies.is_empty() {
                return Err(Error::InvalidInput);
            }
            step.dependencies.extend(previous.take());
            previous = Some(step.key.clone());
        }
        Self::new(steps)
    }

    /// One authorized run, one current attempt per step. Keep nodes in
    /// topological order so readiness and coverage use the same graph.
    pub fn new(mut steps: Vec<Step>) -> Result<Self, Error> {
        if steps.is_empty() {
            return Err(Error::InvalidInput);
        }
        let mut nodes: Vec<Node> = Vec::new();
        while !steps.is_empty() {
            let Some(index) = steps.iter().position(|s| {
                s.dependencies.iter().all(|k| nodes.iter().any(|n| n.step.key == *k))
            }) else {
                return Err(Error::InvalidInput);
            };
            let step = steps.remove(index);
            let key = &step.key;
            if key.step_id.trim().is_empty()
                || key.attempt == 0
                || key.version == 0
                || nodes.iter().any(|n| n.step.key.step_id == key.step_id)
            {
                return Err(Error::InvalidInput);
            }
            for dep in &step.dependencies {
                let parent =
                    nodes.iter().find(|n| n.step.key == *dep).ok_or(Error::InvalidInput)?;
                let output = if parent.step.phase == Phase::Revise {
                    dep.version.checked_add(1)
                } else {
                    Some(dep.version)
                };
                if output != Some(key.version) {
                    return Err(Error::StaleVersion);
                }
            }
            nodes.push(Node { step, state: State::Queued, delivery: None, partial: vec![] });
        }
        Ok(Self { nodes, status: Status::Accepted, error: None })
    }

    pub fn status(&self) -> Status {
        self.status
    }
    pub fn error(&self) -> Option<Error> {
        self.error
    }
    pub fn state(&self, key: &Key) -> Option<State> {
        self.nodes.iter().find(|n| n.step.key == *key).map(|n| n.state)
    }
    fn open(&self) -> bool {
        matches!(self.status, Status::Accepted | Status::Running)
    }
    fn ready_node(&self, n: &Node) -> bool {
        self.open()
            && n.state == State::Queued
            && n.step.dependencies.iter().all(|k| match self.state(k) {
                Some(State::Succeeded) => true,
                Some(State::Returned) => n.step.phase == Phase::Revise,
                _ => false,
            })
    }
    pub fn ready(&self) -> Vec<Key> {
        self.nodes.iter().filter(|n| self.ready_node(n)).map(|n| n.step.key.clone()).collect()
    }

    /// Commit the transition before consuming actions. Serialize cancellation
    /// ahead of pending completions. Rejected callbacks have no side effects.
    pub fn apply(&mut self, source: Source, key: &Key, event: Event) -> Result<Transition, Error> {
        let required = match &event {
            Event::Start => Source::Scheduler,
            Event::Approved | Event::Denied | Event::ApprovalTimeout => Source::Approval,
            Event::AwaitApproval
            | Event::Completed(_)
            | Event::Failed
            | Event::Interrupted(_)
            | Event::Unknown => Source::Runtime,
        };
        if source != required {
            return Err(Error::Denied);
        }
        let i = self.nodes.iter().position(|n| n.step.key == *key).ok_or(Error::StaleVersion)?;
        if !self.open() {
            return Err(Error::Conflict);
        }
        let node = &self.nodes[i];
        let mut delta = Transition::default();
        let next = match (node.state, event) {
            (State::Queued, Event::Start) if self.ready_node(node) => {
                delta.actions.push(Action::Launch(key.clone()));
                State::Running
            }
            (State::Running, Event::AwaitApproval) => State::AwaitingApproval,
            (State::AwaitingApproval, Event::Approved) => State::Running,
            (State::AwaitingApproval, Event::Denied) => {
                self.error = Some(Error::Denied);
                State::Blocked
            }
            (State::AwaitingApproval, Event::ApprovalTimeout) => {
                self.error = Some(Error::ApprovalTimeout);
                State::Blocked
            }
            (State::Running, Event::Completed(delivery)) => {
                let outcome = accept(&node.step, &delivery);
                if outcome != State::Blocked {
                    self.nodes[i].delivery = Some(delivery);
                }
                if outcome == State::Blocked {
                    self.error = Some(Error::MissingEvidence);
                }
                outcome
            }
            (state, Event::Failed) if state.active() => {
                self.error = Some(Error::ToolFailed);
                State::Failed
            }
            (state, Event::Interrupted(refs)) if state.active() => {
                self.nodes[i].partial = refs;
                self.error = Some(Error::OwnershipLost);
                State::Interrupted
            }
            (state, Event::Unknown) if state.active() => {
                self.error = Some(Error::MissingEvidence);
                State::Interrupted
            }
            _ => return Err(Error::Conflict),
        };
        if next == State::Blocked && self.nodes[i].state == State::AwaitingApproval {
            delta.actions.push(Action::Stop(key.clone()));
        }
        self.nodes[i].state = next;
        delta.changes.push((key.clone(), next));
        self.status = match next {
            State::Failed => Status::Failed,
            State::Blocked => Status::Blocked,
            State::Interrupted => Status::Interrupted,
            State::Returned if !self.has_revision_path(key) => {
                self.error = Some(Error::Conflict);
                Status::Blocked
            }
            _ if self
                .nodes
                .iter()
                .all(|n| matches!(n.state, State::Succeeded | State::Returned)) =>
            {
                Status::Succeeded
            }
            _ => Status::Running,
        };
        if !self.open() && self.status != Status::Succeeded {
            self.stop_pending(&mut delta);
        }
        Ok(delta)
    }

    // Only a declared revision may consume a returned review. A direct
    // implementation edge would retain the rejected input version.
    fn has_revision_path(&self, key: &Key) -> bool {
        let mut found = false;
        for n in &self.nodes {
            if n.step.dependencies.contains(key) {
                if n.step.phase != Phase::Revise {
                    return false;
                }
                found = true;
            }
        }
        found
    }

    pub fn cancel(&mut self) -> Transition {
        let mut delta = Transition::default();
        if self.open() {
            self.status = Status::Cancelled;
            self.error = Some(Error::Cancelled);
            self.stop_pending(&mut delta);
        }
        delta
    }

    fn stop_pending(&mut self, delta: &mut Transition) {
        for node in &mut self.nodes {
            let key = &node.step.key;
            if node.state.active() {
                delta.actions.push(Action::Stop(key.clone()));
                node.state = State::Cancelled;
            } else if node.state == State::Queued {
                node.state = if self.status == Status::Cancelled {
                    State::Cancelled
                } else {
                    State::Blocked
                };
            } else {
                continue;
            }
            delta.changes.push((key.clone(), node.state));
        }
    }

    pub fn evidence(&self) -> Evidence {
        let mut evidence = Evidence::default();
        let mut covered = Vec::new();
        let mut builds = Vec::new();
        for n in self.nodes.iter().rev() {
            let key = &n.step.key;
            if !n.partial.is_empty() {
                evidence.partial.push((key.clone(), n.partial.clone()));
            }
            if let Some(delivery) = &n.delivery {
                evidence.deliveries.push((key.clone(), delivery.clone()));
                if matches!(delivery, Delivery::Execution { .. }) {
                    builds.push(key);
                }
                let passed =
                    matches!(delivery, Delivery::Verification { result: Verdict::Passed, .. });

                if passed || covered.contains(&key) {
                    covered.extend(n.step.dependencies.iter().filter(|d| d.version == key.version));
                }
            }
        }
        evidence.deliveries.reverse();
        evidence.verified = self.nodes.iter().any(|n| n.step.phase == Phase::Verify)
            && self
                .nodes
                .iter()
                .filter(|n| n.step.phase == Phase::Verify)
                .all(|n| n.state == State::Succeeded)
            && self
                .nodes
                .iter()
                .filter(|n| n.step.phase == Phase::Implement)
                .all(|n| n.state == State::Succeeded)
            && builds.iter().all(|k| covered.contains(k));
        evidence.trial_ready =
            self.status == Status::Succeeded && !builds.is_empty() && evidence.verified;
        evidence
    }
}

fn accept(step: &Step, delivery: &Delivery) -> State {
    let present = |s: &String| !s.trim().is_empty();
    match (step.phase, delivery) {
        (Phase::Plan, Delivery::Plan(r))
        | (Phase::Delegate, Delivery::Report(r))
        | (Phase::Summarize, Delivery::Summary(r))
            if present(r) =>
        {
            State::Succeeded
        }
        (Phase::Review, Delivery::Review { result, report }) if present(report) => match result {
            ReviewResult::Passed => State::Succeeded,
            ReviewResult::ChangesRequested => State::Returned,
            ReviewResult::Inconclusive => State::Blocked,
        },
        (Phase::Revise, Delivery::Revision { original, artifact, version })
            if present(original)
                && present(artifact)
                && original.trim() != artifact.trim()
                && step.key.version.checked_add(1) == Some(*version) =>
        {
            State::Succeeded
        }
        (Phase::Implement, Delivery::Execution { report, artifacts })
            if present(report) && !artifacts.is_empty() && artifacts.iter().all(present) =>
        {
            State::Succeeded
        }
        (Phase::Verify, Delivery::Verification { result, evidence }) if present(evidence) => {
            match result {
                Verdict::Passed => State::Succeeded,
                Verdict::Failed => State::Failed,
                Verdict::Unknown => State::Blocked,
            }
        }
        _ => State::Blocked,
    }
}

impl Machine {
    /// Close an owned step when a host constraint prevents a valid delivery.
    pub fn block(&mut self, key: &Key, error: Error) -> Result<Transition, Error> {
        if !self.open() || self.state(key) != Some(State::Running) {
            return Err(Error::Conflict);
        }
        let delta = self.apply(Source::Runtime, key, Event::Completed(Delivery::Missing))?;
        self.error = Some(error);
        Ok(delta)
    }

    /// Only the unclaimed suffix may change. Completed attempts remain addressable
    /// even when a recheck returns to a revision earlier in the logical graph.
    pub fn review(
        &mut self,
        plan: &mut super::plan::Plan,
        key: &Key,
        result: ReviewResult,
        report: String,
        fingerprint: &str,
        limit: Option<usize>,
    ) -> Result<Transition, Error> {
        use super::plan::Reject;
        let i = self.nodes.iter().position(|n| n.step.key == *key).ok_or(Error::StaleVersion)?;
        if !self.open()
            || self.nodes[i].state != State::Running
            || self.nodes[i].step.phase != Phase::Review
            || self.nodes[i + 1..].iter().any(|n| n.state != State::Queued)
            || !plan.steps().contains(&self.nodes[i].step)
        {
            return Err(Error::StaleVersion);
        }
        if report.trim().is_empty() || result == ReviewResult::Inconclusive {
            return self.block(key, Error::MissingEvidence);
        }
        let next = if result == ReviewResult::Passed {
            plan.passed(key).map_err(|_| Error::StaleVersion)?;
            plan.steps().iter().position(|s| s.key == *key).ok_or(Error::StaleVersion)? + 1
        } else {
            if let Err(reason) = plan.returned(key, &report, fingerprint, limit) {
                // Preserve the real return even when no retry is authorized.
                self.nodes.truncate(i + 1);
                let delta = self.apply(
                    Source::Runtime,
                    key,
                    Event::Completed(Delivery::Review { result, report }),
                )?;
                self.error = Some(match reason {
                    Reject::Budget => Error::BudgetExceeded,
                    Reject::Stale => Error::StaleVersion,
                    _ => Error::Conflict,
                });
                return Ok(delta);
            }
            let target = &plan.returns().last().ok_or(Error::Conflict)?.target;
            plan.steps().iter().position(|s| s.key == *target).ok_or(Error::StaleVersion)?
        };
        self.nodes.truncate(i + 1);
        self.nodes.extend(plan.steps()[next..].iter().cloned().map(|step| Node {
            step,
            state: State::Queued,
            delivery: None,
            partial: vec![],
        }));
        self.apply(Source::Runtime, key, Event::Completed(Delivery::Review { result, report }))
    }
}
