//! Host-owned results. Never deserialize approvals, artifact IDs or verification
//! verdicts from a model response. Only the proposal and reports are private data.
use super::*;
use serde_json::{Value, json};
use session_engine::collaboration::{
    plan::Plan,
    state::{ReviewResult, Verdict},
};

pub enum Output {
    Review { result: ReviewResult, report: String, text: String },
    Revision { artifact: String, content: String, notes: String },
    Execution { report: String, artifacts: Vec<String>, text: String },
    Verification { result: Verdict, evidence: String, text: String },
}

pub(super) struct Workflow {
    plan: Plan,
    bindings: Vec<(String, String, String)>,
    reference: String,
    pub(super) version: u64,
    drafts: Vec<String>,
    handoffs: Vec<Value>,
    limit: Option<usize>,
}

fn queued(step: &Step, agent: &str, model: &str) -> Attempt {
    Attempt {
        plan: vec![],
        awaiting_approval: false,
        step_id: step.key.step_id.clone(),
        attempt: step.key.attempt,
        version: step.key.version,
        phase: step.phase,
        dependencies: step.dependencies.clone(),
        agent_key: agent.into(),
        requested_model: Some(model.into()),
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
    }
}

impl Workflow {
    fn new(
        plan: Plan,
        catalog: &[CollaborationAgent],
        parent: &str,
        model: &str,
        reference: String,
        content: String,
        limit: Option<usize>,
    ) -> Result<(Self, Machine), Error> {
        if reference.trim().is_empty() || content.trim().is_empty() || !plan.returns().is_empty() {
            return Err(Error::MissingContext);
        }
        let machine = Machine::new(plan.steps().to_vec())?;
        let version = plan.steps()[0].key.version;
        let mut bindings = vec![];
        for node in plan.nodes() {
            if node.id == "planning" {
                return Err(Error::Conflict);
            }
            let (agent, model) = if let Some(agent) = &node.agent {
                let mut rows = catalog.iter().filter(|a| a.key == *agent);
                let row = rows.next().ok_or(Error::Denied)?;
                if rows.next().is_some()
                    || agent == parent
                    || config_agent::can_delegate_from_agent(agent)
                {
                    return Err(Error::Denied);
                }
                if let Some(error) = row.unavailable_reason {
                    return Err(error);
                }
                (agent.as_str(), row.effective_model.as_deref().ok_or(Error::MissingModel)?)
            } else {
                (parent, model)
            };
            if model.trim().is_empty() {
                return Err(Error::MissingModel);
            }
            bindings.push((node.id.clone(), agent.into(), model.into()));
        }
        Ok((
            Self {
                plan,
                bindings,
                reference,
                version,
                drafts: vec![content],
                handoffs: vec![],
                limit,
            },
            machine,
        ))
    }

    fn next(&self, m: &Machine) -> Result<Attempt, Error> {
        let ready = m.ready();
        let [k] = ready.as_slice() else { return Err(Error::Conflict) };
        if k.version != self.version {
            return Err(Error::StaleVersion);
        }
        let step = self.plan.steps().iter().find(|s| s.key == *k).ok_or(Error::StaleVersion)?;
        let (_, agent, model) =
            self.bindings.iter().find(|b| b.0 == k.step_id).ok_or(Error::Denied)?;
        Ok(queued(step, agent, model))
    }

    pub(super) fn inputs(&self, a: &Attempt, m: &Machine) -> Value {
        json!({"step":key(a),"dependencies":a.dependencies,"phase":a.phase,
            "proposal":{"reference":self.reference,"version":self.version,"content":self.drafts.last()},
            "handoffs":self.handoffs,"verified":m.evidence().verified})
    }

    fn advance(&mut self, m: &mut Machine, k: &Key, output: Output) -> Result<Vec<String>, Error> {
        if m.state(k) != Some(State::Running) || self.version != k.version {
            return Err(Error::StaleVersion);
        }
        let phase =
            self.plan.steps().iter().find(|s| s.key == *k).ok_or(Error::StaleVersion)?.phase;
        let original = &self.drafts[self.drafts.len() - 1];
        let mut refs = vec![self.reference.clone()];
        let data = match (phase, output) {
            (Phase::Review, Output::Review { result, report, text }) if !text.trim().is_empty() => {
                m.review(&mut self.plan, k, result, report.clone(), original, self.limit)?;
                refs.push(report.clone());
                json!({"report":report,"review":format!("{result:?}"),"text":text})
            }
            (Phase::Revise, Output::Revision { artifact, content, notes })
                if !content.trim().is_empty() && !notes.trim().is_empty() =>
            {
                if self.drafts.iter().any(|d| d.split_whitespace().eq(content.split_whitespace())) {
                    m.block(k, Error::Conflict)?;
                    return Ok(refs);
                }
                let version = k.version.checked_add(1).ok_or(Error::StaleVersion)?;
                m.apply(
                    Source::Runtime,
                    k,
                    Event::Completed(Delivery::Revision {
                        version,
                        original: self.reference.clone(),
                        artifact: artifact.clone(),
                    }),
                )?;
                if m.state(k) == Some(State::Succeeded) {
                    refs.push(artifact.clone());
                    self.reference = artifact.clone();
                    self.drafts.push(content);
                    self.version = version;
                }
                json!({"artifact":artifact,"version":version,"notes":notes})
            }
            (Phase::Implement, Output::Execution { report, artifacts, text })
                if !text.trim().is_empty() =>
            {
                m.apply(
                    Source::Runtime,
                    k,
                    Event::Completed(Delivery::Execution {
                        report: report.clone(),
                        artifacts: artifacts.clone(),
                    }),
                )?;
                refs.push(report.clone());
                refs.extend(artifacts.iter().cloned());
                json!({"report":report,"artifacts":artifacts,"text":text})
            }
            (Phase::Verify, Output::Verification { result, evidence, text })
                if !text.trim().is_empty() =>
            {
                m.apply(
                    Source::Runtime,
                    k,
                    Event::Completed(Delivery::Verification { result, evidence: evidence.clone() }),
                )?;
                refs.push(evidence.clone());
                json!({"evidence":evidence,"verification":format!("{result:?}"),"text":text})
            }
            _ => {
                m.block(k, Error::MissingEvidence)?;
                return Ok(refs);
            }
        };
        refs.retain(|r| !r.trim().is_empty());
        self.handoffs.push(json!({"source":k,"delivery":data}));
        Ok(refs)
    }
}

impl Direct {
    /// Register before invoking the planner. Existing requests never acquire a producer.
    pub async fn register_planning(
        req: Request,
        session: &str,
        message: &str,
        parent: &str,
        model: &str,
        visible_assistant: Option<String>,
        publish: Publish,
    ) -> Result<Registration, Error> {
        let step = Step {
            key: Key { step_id: "planning".into(), attempt: 1, version: 1 },
            phase: Phase::Plan,
            dependencies: vec![],
        };
        Self::register_steps(
            req,
            session,
            message,
            visible_assistant,
            vec![queued(&step, parent, model)],
            publish,
        )
        .await
    }

    /// Only materialize a queued attempt once its version is known. Store keys
    /// are immutable, so speculative successors cannot be overwritten on return.
    pub async fn install_plan(
        &mut self,
        plan: Plan,
        catalog: &[CollaborationAgent],
        proposal: Option<String>,
        request: &str,
        limit: Option<usize>,
    ) -> Result<(), Error> {
        let mut a = self.current().clone();
        if a.phase != Phase::Plan || a.status != Status::Running {
            return Err(Error::Conflict);
        }
        let (reference, content) = match proposal {
            Some(content) if self.proposal.as_ref() == Some(&content) => {
                (self.source.clone().ok_or(Error::MissingContext)?, content)
            }
            Some(_) => return Err(Error::StaleVersion),
            None => (self.snapshot.run.parent_message_id.clone(), request.to_owned()),
        };
        let (workflow, machine) = Workflow::new(
            plan,
            catalog,
            &a.agent_key,
            a.requested_model.as_deref().ok_or(Error::MissingModel)?,
            reference,
            content,
            limit,
        )?;
        let next = workflow.next(&machine)?;
        a.plan = workflow
            .plan
            .steps()
            .iter()
            .zip(workflow.plan.nodes())
            .zip(&workflow.bindings)
            .map(|((step, node), (_, agent, _))| vw_api_session::CollaborationPlanStep {
                key: step.key.clone(),
                phase: step.phase,
                agent_key: agent.clone(),
                dependencies: step.dependencies.clone(),
                input: node.input.clone(),
                return_to: node.return_to.clone(),
            })
            .collect();
        self.machine.apply(
            Source::Runtime,
            &key(&a),
            Event::Completed(Delivery::Plan(self.snapshot.run.run_id.clone())),
        )?;
        a.status = Status::Succeeded;
        a.finished_at_ms = Some(now_ms());
        self.machine = machine;
        self.workflow = Some(workflow);
        self.commit(vec![a, next], None).await?;
        self.index += 1;
        Ok(())
    }

    pub fn verified(&self) -> bool {
        self.machine.evidence().verified
    }
    pub fn trial_ready(&self) -> bool {
        self.machine.evidence().trial_ready
    }

    /// Called after the controlled child ended successfully, or after the
    /// tool-free parent produced a revision. The caller pins the original claim.
    pub async fn deliver(
        &mut self,
        k: &Key,
        child: Option<(&str, u64)>,
        model: String,
        output: Output,
    ) -> Result<(), Error> {
        let mut a = self.current().clone();
        if key(&a) != *k || a.status != Status::Running || self.workflow.is_none() {
            return Err(Error::StaleVersion);
        }
        match (a.phase, child) {
            (Phase::Revise, None) => {}
            (Phase::Review | Phase::Implement | Phase::Verify, Some((id, turn)))
                if a.child_session_id.as_deref() == Some(id) && turn > 0 =>
            {
                a.turn = Some(turn)
            }
            _ => return Err(Error::StaleVersion),
        }
        if model.trim().is_empty() {
            return Err(Error::MissingEvidence);
        }
        if self.machine.state(k) == Some(State::AwaitingApproval) {
            self.machine.apply(Source::Approval, k, Event::Approved)?;
        }
        let workflow = self.workflow.as_mut().ok_or(Error::Conflict)?;
        // Parent LlmStep exposes the requested model only.
        if child.is_some() {
            a.actual_model = Some(model);
        }
        a.evidence_refs.extend(workflow.advance(&mut self.machine, k, output)?);
        a.finished_at_ms = Some(now_ms());
        a.status = match self.machine.state(k) {
            Some(State::Returned) => Status::Returned,
            Some(State::Succeeded) => Status::Succeeded,
            Some(State::Failed) => Status::Failed,
            Some(State::Blocked) => Status::Blocked,
            _ => return Err(Error::Conflict),
        };
        let error = self
            .machine
            .error()
            .or_else(|| (a.status == Status::Failed).then_some(Error::ToolFailed));
        a.error = error;
        let mut changed = vec![a];
        if self.machine.status() == Status::Running {
            changed.push(workflow.next(&self.machine)?);
        }
        self.commit(changed, error).await?;
        if let Some(e) = error {
            return Err(e);
        }
        self.index += 1;
        Ok(())
    }
}

#[cfg(test)]
#[path = "revision_tests.rs"]
mod tests;
