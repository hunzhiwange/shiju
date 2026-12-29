//! Model proposals are data only. The host supplies the visible source, role
//! constraints and budget. Actions imply required deliveries via state::Machine.
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use vw_api_session::{
    CollaborationAgent, CollaborationDependency as Key, CollaborationPhase as Phase,
};

use super::state::{Machine, Step};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Review,
    Revise,
    Recheck,
    Implement,
    Verify,
    Summarize,
}

impl Action {
    pub fn phase(self) -> Phase {
        match self {
            Self::Review | Self::Recheck => Phase::Review,
            Self::Revise => Phase::Revise,
            Self::Implement => Phase::Implement,
            Self::Verify => Phase::Verify,
            Self::Summarize => Phase::Summarize,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub action: Action,
    pub agent: Option<String>,
    /// One-based position in the original selection, including duplicate keys.
    pub occurrence: Option<usize>,
    /// Visible source or a direct predecessor's delivery.
    pub input: String,
    pub dependencies: Vec<String>,
    pub return_to: Option<String>,
}

/// Trusted request context, never deserialized from the model.
pub struct Requirements {
    pub catalog: Vec<CollaborationAgent>,
    pub roles: Vec<(Action, String)>,
    /// For unbound requests only: independently established names or keys
    /// for each requested action, in order. Empty evidence cannot select anyone.
    pub evidence: Vec<(Action, String)>,
    pub source: String,
    pub version: u64,
    pub allow_revision: bool,
    pub require_recheck: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    Duplicate,
    Input,
    Cycle,
    Disconnected,
    Order,
    Role,
    Unavailable,
    Ambiguous,
    MissingRecheck,
    ReturnTarget,
    Stale,
    NoProgress,
    Budget,
}

#[derive(Debug)]
pub struct Return {
    pub from: Key,
    pub target: Key,
    /// Reference to the review report, not its contents.
    pub reason: String,
    fingerprint: String,
}

#[derive(Debug)]
pub struct Plan {
    nodes: Vec<Node>,
    steps: Vec<Step>,
    returns: Vec<Return>,
}

fn role(node: &Node, req: &Requirements, index: usize) -> Result<(), Reject> {
    let key = node.agent.as_deref().filter(|key| !key.trim().is_empty()).ok_or(Reject::Role)?;
    let mut matches = req.catalog.iter().filter(|a| a.key == key);
    let agent = matches.next().ok_or(Reject::Unavailable)?;
    if matches.next().is_some()
        || agent.unavailable_reason.is_some()
        || agent.effective_model.as_deref().is_none_or(|m| m.trim().is_empty())
    {
        return Err(Reject::Unavailable);
    }
    if req.roles.is_empty() {
        let (action, name) = req.evidence.get(index).ok_or(Reject::Role)?;
        if node.occurrence.is_some()
            || *action != node.action
            || name.trim().is_empty()
            || (name != key && *name != agent.display_name)
        {
            return Err(Reject::Role);
        }
        if req.catalog.iter().any(|a| a.key != key && (a.key == *name || a.display_name == *name)) {
            return Err(Reject::Ambiguous);
        }
    } else {
        let (action, expected) = req.roles.get(index).ok_or(Reject::Role)?;
        if node.occurrence != Some(index + 1) || expected != key || *action != node.action {
            return Err(Reject::Role);
        }
    }
    Ok(())
}

// Check ordinary edges independently. A return declaration cannot make an
// orphan reachable or turn an ordinary cycle into a legal retry.
fn graph(nodes: &[Node], source: &str) -> Result<(), Reject> {
    let mut ids = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.id.trim().is_empty()
            || n.id.trim() != n.id
            || n.id == source
            || ids.insert(n.id.as_str(), i).is_some()
        {
            return Err(Reject::Duplicate);
        }
    }
    let mut children = vec![Vec::new(); nodes.len()];
    let mut remaining = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        let mut deps = HashSet::new();
        for d in &n.dependencies {
            let parent = *ids.get(d.as_str()).ok_or(Reject::Input)?;
            if !deps.insert(parent) {
                return Err(Reject::Duplicate);
            }
            children[parent].push(i);
        }
        remaining.push(deps.len());
    }
    let mut ready: Vec<_> = (0..nodes.len()).filter(|&i| remaining[i] == 0).collect();
    let mut visited = 0;
    while let Some(i) = ready.pop() {
        visited += 1;
        for &child in &children[i] {
            remaining[child] -= 1;
            if remaining[child] == 0 {
                ready.push(child);
            }
        }
    }
    if visited != nodes.len() {
        return Err(Reject::Cycle);
    }
    if nodes.is_empty() {
        return Err(Reject::Disconnected);
    }
    for (i, n) in nodes.iter().enumerate() {
        if (n.input != source && !n.dependencies.contains(&n.input))
            || (n.input == source && !n.dependencies.is_empty())
        {
            return Err(Reject::Input);
        }
        if children[i].iter().any(|&child| child <= i) {
            return Err(Reject::Order);
        }
        if i + 1 < nodes.len() && children[i].is_empty() {
            return Err(Reject::Disconnected);
        }
    }
    // All named occurrences are ordered, and revision and summary are barriers.
    // Listing two adjacent stages without a dependency permits premature dispatch.
    if nodes.windows(2).any(|pair| !pair[1].dependencies.contains(&pair[0].id)) {
        return Err(Reject::Order);
    }
    Ok(())
}

pub fn validate(nodes: Vec<Node>, req: &Requirements) -> Result<Plan, Reject> {
    use Action::*;
    if req.source.trim().is_empty() || req.version == 0 {
        return Err(Reject::Input);
    }
    graph(&nodes, &req.source)?;
    let mut count = 0;
    let mut implemented = false;
    let mut verified = false;
    let mut checked = false;
    let mut steps = Vec::new();
    let mut keys: HashMap<String, Key> = HashMap::new();
    let mut version = req.version;
    for (i, n) in nodes.iter().enumerate() {
        let prev = i.checked_sub(1).map(|p| &nodes[p]);
        let next = nodes.get(i + 1);
        if let Some(target) = &n.return_to {
            let revision = match n.action {
                Review => next,
                Recheck => prev,
                _ => None,
            };
            if !req.allow_revision
                || !revision.is_some_and(|v| v.action == Revise && &v.id == target)
            {
                return Err(Reject::ReturnTarget);
            }
        }
        if matches!(n.action, Revise | Summarize) {
            if n.agent.is_some() || n.occurrence.is_some() {
                return Err(Reject::Role);
            }
        } else {
            // An implicit recheck reuses its original binding. An explicitly
            // repeated mention must consume its own position.
            if !(req.require_recheck
                && n.action == Recheck
                && !(req.roles.is_empty()
                    && req.evidence.get(count).is_some_and(|(action, _)| *action == Recheck))
                && i >= 2
                && n.agent == nodes[i - 2].agent
                && n.occurrence == nodes[i - 2].occurrence)
            {
                role(n, req, count)?;
                count += 1;
            }
        }
        match n.action {
            Review if !implemented => {}
            Revise if !implemented => {
                if !prev.is_some_and(|r| {
                    r.action == Review
                        && r.return_to.as_ref() == Some(&n.id)
                        && n.input == r.id
                        && n.dependencies.len() == 1
                }) {
                    return Err(Reject::ReturnTarget);
                }
                checked = false;
            }
            Recheck if !implemented => {
                if !prev.is_some_and(|v| {
                    v.action == Revise && n.input == v.id && n.dependencies.len() == 1
                }) {
                    return Err(Reject::ReturnTarget);
                }
                checked = true;
            }
            Implement if !verified => {
                if req.require_recheck && !checked {
                    return Err(Reject::MissingRecheck);
                }
                implemented = true;
            }
            Verify if implemented => verified = true,
            Summarize if i + 1 == nodes.len() && implemented => {}
            _ => return Err(Reject::Order),
        }
        let key = Key { step_id: n.id.clone(), attempt: 1, version };
        let dependencies = n.dependencies.iter().map(|id| keys[id].clone()).collect();
        keys.insert(n.id.clone(), key.clone());
        steps.push(Step { key, phase: n.action.phase(), dependencies });
        if n.action == Revise {
            version = version.checked_add(1).ok_or(Reject::Stale)?;
        }
    }
    if nodes.last().is_none_or(|n| n.action != Summarize) {
        return Err(Reject::Order);
    }
    if count != if req.roles.is_empty() { req.evidence.len() } else { req.roles.len() } {
        return Err(Reject::Role);
    }
    Machine::new(steps.clone()).map_err(|_| Reject::Stale)?;
    Ok(Plan { nodes, steps, returns: vec![] })
}

impl Plan {
    /// Current attempt keys. After a retry, resolve prior attempts from history.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
    /// Logical graph. Use steps() for versioned execution dependencies.
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }
    pub fn returns(&self) -> &[Return] {
        &self.returns
    }

    /// Apply a trusted pass before scheduling the conditional revision.
    pub fn passed(&mut self, review: &Key) -> Result<(), Reject> {
        let i = self.steps.iter().position(|s| s.key == *review).ok_or(Reject::Stale)?;
        if !matches!(self.nodes[i].action, Action::Review | Action::Recheck)
            || self.returns.iter().any(|r| r.from == *review)
        {
            return Err(Reject::Stale);
        }
        if self.nodes[i].action == Action::Recheck || self.nodes[i].return_to.is_none() {
            self.nodes[i].return_to = None;
            return Ok(());
        }
        self.nodes[i].return_to = None;
        let skipped = self.nodes.remove(i + 1);
        self.steps.remove(i + 1);
        for (node, step) in self.nodes.iter_mut().zip(&mut self.steps).skip(i + 1) {
            if node.return_to.as_ref() == Some(&skipped.id) {
                node.return_to = None;
            }
            if node.input == skipped.id {
                node.input = review.step_id.clone();
            }
            for id in &mut node.dependencies {
                if *id == skipped.id {
                    *id = review.step_id.clone();
                }
            }
            step.key.version -= 1;
            for dep in &mut step.dependencies {
                if dep.step_id == skipped.id {
                    *dep = review.clone();
                } else {
                    dep.version -= 1;
                }
            }
        }
        Ok(())
    }

    /// Only for an owned ChangesRequested event. The host supplies the reviewed
    /// content fingerprint and retains completed attempts in persistent history.
    /// A retry's first dependency deliberately points outside the new suffix.
    pub fn returned(
        &mut self,
        review: &Key,
        reason: &str,
        fingerprint: &str,
        limit: Option<usize>,
    ) -> Result<(), Reject> {
        let i = self.steps.iter().position(|s| s.key == *review).ok_or(Reject::Stale)?;
        let target = self.nodes[i].return_to.as_ref().ok_or(Reject::ReturnTarget)?;
        if self.returns.iter().any(|r| r.from == *review) {
            return Err(Reject::Stale);
        }
        if reason.trim().is_empty() || fingerprint.trim().is_empty() {
            return Err(Reject::Input);
        }
        if self.returns.len() >= limit.unwrap_or(1) {
            return Err(Reject::Budget);
        }
        if self.returns.iter().any(|r| r.fingerprint == fingerprint.trim()) {
            return Err(Reject::NoProgress);
        }
        let j =
            self.steps.iter().position(|s| &s.key.step_id == target).ok_or(Reject::ReturnTarget)?;
        if j < i {
            if !self.returns.iter().any(|r| r.target == self.steps[j].key) {
                return Err(Reject::Stale);
            }
            let mut suffix = self.steps[j..].to_vec();
            for step in &mut suffix {
                advance(&mut step.key)?;
                for dep in &mut step.dependencies {
                    advance(dep)?;
                }
            }
            suffix[0].dependencies = vec![review.clone()];
            self.steps.truncate(j);
            self.steps.extend(suffix);
        }
        self.returns.push(Return {
            from: review.clone(),
            target: self.steps[j].key.clone(),
            reason: reason.into(),
            fingerprint: fingerprint.trim().into(),
        });
        Ok(())
    }
}

fn advance(key: &mut Key) -> Result<(), Reject> {
    key.version = key.version.checked_add(1).ok_or(Reject::Stale)?;
    key.attempt = key.attempt.checked_add(1).ok_or(Reject::Stale)?;
    Ok(())
}
