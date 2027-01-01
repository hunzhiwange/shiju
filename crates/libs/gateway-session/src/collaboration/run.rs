//! A single producer owns the machine. Never derive dispatch from replayed deltas.
use session_engine::{
    collaboration::state::{Delivery, Event, Machine, Source, State, Step},
    processor_clock::now_ms,
};
use session_store::{CollaborationRegistration, SessionStore};
use std::sync::Arc;
use vw_api_session::{
    CollaborationAction as Action, CollaborationAgent, CollaborationAttempt as Attempt,
    CollaborationDelta as Delta, CollaborationDependency as Key, CollaborationError as Error,
    CollaborationIntent, CollaborationMode, CollaborationPhase as Phase, CollaborationRun,
    CollaborationSelection, CollaborationSnapshot as Snapshot, CollaborationStatus as Status,
};
use vw_api_transport::ProjectScope;

pub mod revision;

#[derive(Clone)]
pub struct Request {
    pub scope: ProjectScope,
    pub request_id: String,
    pub run_id: String,
    pub owner: String,
    pub fingerprint: String,
    pub new_parent: bool,
}

pub fn key(a: &Attempt) -> Key {
    Key { step_id: a.step_id.clone(), attempt: a.attempt, version: a.version }
}

pub(super) fn ordered(
    intent: &CollaborationIntent,
    catalog: &[CollaborationAgent],
    parent: &str,
    model: &str,
) -> Result<Vec<Attempt>, Error> {
    intent.validate()?;
    if intent.mode != CollaborationMode::Direct {
        return Err(Error::InsufficientCapability);
    }
    let targets: Vec<_> = match intent.selection.as_ref().ok_or(Error::NoCandidates)? {
        CollaborationSelection::Keys(keys) => keys.iter().map(|k| (k, None)).collect(),
        CollaborationSelection::Mentions(ms) => {
            let mut end = 0;
            let mut task = false;
            for m in ms {
                task |= !intent.body[end..m.start].trim().is_empty();
                end = m.end;
            }
            if !task && intent.body[end..].trim().is_empty() {
                return Err(Error::Ambiguous);
            }
            ms.iter().map(|m| (&m.key, Some(&m.label[1..]))).collect()
        }
    };
    let mut steps = Vec::new();
    let mut inputs = Vec::new();
    for (k, label) in targets {
        let mut rows = catalog.iter().filter(|a| a.key == *k);
        let row = rows.next().ok_or(Error::Denied)?;
        if rows.next().is_some() {
            return Err(Error::Ambiguous);
        }
        // A delegated step runs in a separate child session, even when it uses
        // the parent's agent profile. The catalog determines eligibility.
        if let Some(err) = row.unavailable_reason {
            return Err(err);
        }
        if label.is_some_and(|l| l != row.display_name) {
            return Err(Error::StaleVersion);
        }
        let step = Attempt {
            plan: vec![],
            awaiting_approval: false,
            step_id: format!("delegate-{}", steps.len() + 1),
            attempt: 1,
            version: 1,
            phase: Phase::Delegate,
            dependencies: inputs.last().cloned().into_iter().collect(),
            agent_key: k.clone(),
            requested_model: Some(row.effective_model.clone().ok_or(Error::MissingModel)?),
            actual_model: None,
            child_session_id: None,
            turn: None,
            status: Status::Queued,
            started_at_ms: None,
            finished_at_ms: None,
            summary: String::new(),
            evidence_refs: vec![],
            actions: vec![],
            error: None,
        };
        inputs.push(key(&step));
        steps.push(step);
    }
    steps.push(Attempt {
        step_id: "summary".into(),
        phase: Phase::Summarize,
        dependencies: inputs,
        agent_key: parent.into(),
        requested_model: Some(model.into()),
        ..steps[0].clone()
    });
    Ok(steps)
}

pub type Publish = Arc<dyn Fn(Delta) + Send + Sync>;
pub enum Registration {
    Existing(Snapshot),
    Producer(Direct),
}

pub struct Direct {
    store: SessionStore,
    scope: ProjectScope,
    owner: String,
    publish: Publish,
    snapshot: Snapshot,
    machine: Machine,
    workflow: Option<revision::Workflow>,
    index: usize,
    source: Option<String>,
    proposal: Option<String>,
    // Private handoffs never enter the event log.
    reports: Vec<(Key, String)>,
}

impl Direct {
    pub async fn register(
        req: Request,
        session: &str,
        message: &str,
        parent: &str,
        model: &str,
        visible_assistant: Option<String>,
        intent: &CollaborationIntent,
        catalog: &[CollaborationAgent],
        publish: Publish,
    ) -> Result<Registration, Error> {
        let attempts = ordered(intent, catalog, parent, model)?;
        Self::register_steps(req, session, message, visible_assistant, attempts, publish).await
    }

    async fn register_steps(
        req: Request,
        session: &str,
        message: &str,
        visible_assistant: Option<String>,
        attempts: Vec<Attempt>,
        publish: Publish,
    ) -> Result<Registration, Error> {
        let machine = Machine::new(
            attempts
                .iter()
                .map(|a| Step { key: key(a), phase: a.phase, dependencies: a.dependencies.clone() })
                .collect(),
        )?;
        let now = now_ms();
        let initial = Snapshot {
            run: CollaborationRun {
                parent_session_id: session.into(),
                parent_message_id: message.into(),
                request_id: req.request_id,
                run_id: req.run_id,
                seq: 1,
                plan_version: 1,
                status: Status::Accepted,
                created_at_ms: now,
                updated_at_ms: now,
                finished_at_ms: None,
                summary: String::new(),
                actions: vec![Action::Stop],
                error: None,
            },
            attempts,
        };
        let scope = req.scope;
        let owner = req.owner;
        let (store, scope, owner, registration, source, proposal) =
            agent_database::run_isolated(move || {
                let store = session_store::ui_store::runtime_session_store()?;
                // Link only the latest assistant message if it is still in the
                // effective parent context. Never recover hidden history by search.
                let source = if let Some(text) = visible_assistant.as_deref() {
                    store
                        .load_session_message_page(&scope, &initial.run.parent_session_id, None, 2)?
                        .records
                        .into_iter()
                        .filter(|r| r.message_id != Some(initial.run.parent_message_id.clone()))
                        .max_by_key(|r| r.seq_no)
                        .filter(|r| {
                            r.message.role == session_ui_types::ChatRole::Assistant
                                && r.message.content == text
                        })
                        .and_then(|r| r.message_id)
                } else {
                    None
                };
                let registration = store.register_collaboration(
                    &scope,
                    scope.user_id().as_ref(),
                    &req.fingerprint,
                    req.new_parent,
                    &owner,
                    &initial,
                )?;
                Ok::<_, anyhow::Error>((
                    store,
                    scope,
                    owner,
                    registration,
                    source,
                    visible_assistant,
                ))
            })
            .await
            .map_err(|_| Error::OwnershipLost)?
            .map_err(|_| Error::Conflict)?;
        let snapshot = match registration {
            CollaborationRegistration::Existing(s) => return Ok(Registration::Existing(s)),
            CollaborationRegistration::Created(s) => s,
        };
        publish(Delta { run: snapshot.run.clone(), changed_attempts: snapshot.attempts.clone() });
        Ok(Registration::Producer(Self {
            store,
            scope,
            owner,
            publish,
            snapshot,
            machine,
            workflow: None,
            index: 0,
            source,
            proposal,
            reports: vec![],
        }))
    }

    pub fn current(&self) -> &Attempt {
        &self.snapshot.attempts[self.index]
    }
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    async fn commit(
        &mut self,
        mut changed_attempts: Vec<Attempt>,
        error: Option<Error>,
    ) -> Result<(), Error> {
        let mut run = self.snapshot.run.clone();
        run.seq += 1;
        run.updated_at_ms = now_ms().max(run.updated_at_ms);
        run.status = self.machine.status();
        if let Some(workflow) = &self.workflow {
            run.plan_version = workflow.version;
            if run.status == Status::Accepted {
                run.status = Status::Running;
            }
        }
        run.error = error;
        if !super::history::active(run.status) {
            run.finished_at_ms = Some(run.updated_at_ms);
            run.actions = vec![Action::ViewDetails];
            if run.status == Status::Succeeded {
                run.summary = changed_attempts[0].summary.clone();
            }
        }
        for attempt in &mut changed_attempts {
            if attempt.status != Status::Running {
                attempt.awaiting_approval = false;
            }
        }
        let delta = Delta { run, changed_attempts };
        let (store, scope, owner) = (self.store.clone(), self.scope.clone(), self.owner.clone());
        let (snapshot, delta) = agent_database::run_isolated(move || {
            store
                .commit_collaboration(&scope, scope.user_id().as_ref(), &owner, &delta)
                .map(|s| (s, delta))
        })
        .await
        .map_err(|_| Error::OwnershipLost)?
        .map_err(|_| Error::OwnershipLost)?;
        self.snapshot = snapshot;
        (self.publish)(delta);
        Ok(())
    }

    pub async fn claim(&mut self) -> Result<serde_json::Value, Error> {
        let mut a = self.current().clone();
        let inputs = if let Some(workflow) = &self.workflow {
            workflow.inputs(&a, &self.machine)
        } else {
            let mut inputs = Vec::new();
            for dep in &a.dependencies {
                let (_, text) =
                    self.reports.iter().find(|(k, _)| k == dep).ok_or(Error::MissingEvidence)?;
                inputs.push(serde_json::json!({"source":dep,"report":text}));
            }
            serde_json::Value::Array(inputs)
        };
        self.machine.apply(Source::Scheduler, &key(&a), Event::Start)?;
        a.status = Status::Running;
        a.started_at_ms = Some(now_ms());
        if self.index == 0 {
            a.evidence_refs.push(self.snapshot.run.parent_message_id.clone());
            a.evidence_refs.extend(self.source.clone());
        }
        self.commit(vec![a], None).await?;
        Ok(inputs)
    }

    pub async fn created(&mut self, id: String) -> Result<(), Error> {
        let mut a = self.current().clone();
        if !matches!(a.phase, Phase::Delegate | Phase::Review | Phase::Implement | Phase::Verify)
            || a.status != Status::Running
            || a.child_session_id.is_some()
            || id == self.snapshot.run.parent_session_id
            || self.snapshot.attempts.iter().any(|x| x.child_session_id.as_ref() == Some(&id))
        {
            return Err(Error::Conflict);
        }
        a.child_session_id = Some(id);
        self.commit(vec![a], None).await
    }

    pub async fn awaiting(&mut self, id: &str) -> Result<(), Error> {
        if self.current().child_session_id.as_deref() != Some(id) {
            return Err(Error::Conflict);
        }
        let k = key(self.current());
        if self.machine.state(&k) == Some(State::Running) {
            self.machine.apply(Source::Runtime, &k, Event::AwaitApproval)?;
            let mut attempt = self.current().clone();
            attempt.awaiting_approval = true;
            self.commit(vec![attempt], None).await?;
        }
        Ok(())
    }

    pub async fn report(
        &mut self,
        id: &str,
        turn: u64,
        message: String,
        model: String,
        text: String,
    ) -> Result<(), Error> {
        let mut a = self.current().clone();
        if a.phase != Phase::Delegate
            || a.child_session_id.as_deref() != Some(id)
            || turn == 0
            || message.trim().is_empty()
            || model.trim().is_empty()
            || text.trim().is_empty()
        {
            return Err(Error::MissingEvidence);
        }
        let k = key(&a);
        // Only a successful terminal report from the controlled runtime can clear
        // the pending gate. A model assertion alone is never an approval.
        if self.machine.state(&k) == Some(State::AwaitingApproval) {
            self.machine.apply(Source::Approval, &k, Event::Approved)?;
        }
        a.turn = Some(turn);
        a.actual_model = Some(model);
        a.evidence_refs.push(message.clone());
        if text.trim_start().starts_with("CHANGES_REQUESTED") {
            self.machine.apply(Source::Runtime, &k, Event::Completed(Delivery::Missing))?;
            a.status = Status::Blocked;
            a.error = Some(Error::Conflict);
            a.finished_at_ms = Some(now_ms());
            let mut changed = vec![a];
            for pending in &self.snapshot.attempts[self.index + 1..] {
                let mut blocked = pending.clone();
                blocked.status = Status::Blocked;
                blocked.finished_at_ms = Some(now_ms());
                changed.push(blocked);
            }
            self.commit(changed, Some(Error::Conflict)).await?;
            return Err(Error::Conflict);
        }
        let visible = text
            .trim_start()
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("PUBLIC:"))
            .unwrap_or("")
            .trim();
        self.complete(a, Delivery::Report(message), visible).await?;
        self.reports.push((k, text.chars().take(8192).collect()));
        self.index += 1;
        Ok(())
    }

    async fn complete(
        &mut self,
        mut a: Attempt,
        delivery: Delivery,
        text: &str,
    ) -> Result<(), Error> {
        self.machine.apply(Source::Runtime, &key(&a), Event::Completed(delivery))?;
        a.status = Status::Succeeded;
        a.finished_at_ms = Some(now_ms());
        a.summary = text
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("")
            .chars()
            .take(160)
            .collect();
        self.commit(vec![a], None).await
    }

    /// Called only after the parent assistant message has been saved.
    pub async fn finish(mut self, message: String, text: &str) -> Result<(), Error> {
        let mut a = self.current().clone();
        if a.phase != Phase::Summarize || message.trim().is_empty() || text.trim().is_empty() {
            return Err(Error::MissingEvidence);
        }
        a.evidence_refs.push(message.clone());
        self.complete(a, Delivery::Summary(message), text).await
    }

    pub async fn fail(&mut self, error: Error) -> Result<(), Error> {
        self.fail_with_artifacts(error, vec![]).await
    }

    pub async fn fail_with_artifacts(
        &mut self,
        error: Error,
        artifacts: Vec<String>,
    ) -> Result<(), Error> {
        if !super::history::active(self.snapshot.run.status) {
            return Ok(());
        }
        let k = key(self.current());
        let delta = match error {
            Error::Cancelled => self.machine.cancel(),
            Error::OwnershipLost => {
                self.machine.apply(Source::Runtime, &k, Event::Interrupted(artifacts.clone()))?
            }
            Error::Denied | Error::ApprovalTimeout
                if self.machine.state(&k) == Some(State::AwaitingApproval) =>
            {
                self.machine.apply(
                    Source::Approval,
                    &k,
                    if error == Error::Denied { Event::Denied } else { Event::ApprovalTimeout },
                )?
            }
            Error::MissingEvidence if self.machine.state(&k) == Some(State::Running) => {
                self.machine.apply(Source::Runtime, &k, Event::Completed(Delivery::Missing))?
            }
            _ => self.machine.apply(Source::Runtime, &k, Event::Failed)?,
        };
        let mut changed = vec![];
        for (key_changed, state) in delta.changes {
            let Some(mut a) =
                self.snapshot.attempts.iter().find(|a| key(a) == key_changed).cloned()
            else {
                // The planned suffix has never been dispatched or persisted.
                if self.workflow.is_some() && matches!(state, State::Blocked | State::Cancelled) {
                    continue;
                }
                return Err(Error::StaleVersion);
            };
            if key_changed == k {
                a.evidence_refs.extend(artifacts.iter().cloned());
            }
            a.status = match state {
                State::Blocked => Status::Blocked,
                State::Cancelled => Status::Cancelled,
                State::Interrupted => Status::Interrupted,
                _ => Status::Failed,
            };
            a.finished_at_ms = Some(now_ms());
            a.error = Some(error);
            changed.push(a);
        }
        self.commit(changed, Some(error)).await
    }
}
