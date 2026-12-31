use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use vw_api_transport::id::TenantScope;

use session_port::llm_raw::LlmRawArtifact;
use session_store::LlmRawStepKey;

const DEFAULT_PENDING_RAW_COMMIT_TTL: Duration = Duration::from_secs(10 * 60);
const DEFAULT_MAX_PENDING_RAW_COMMIT_TURNS: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RawCommitKey {
    tenant: TenantScope,
    project_id: String,
    session_id: String,
    turn_id: String,
}

#[derive(Debug, Clone)]
struct PendingArtifact {
    version: u64,
    inserted_at: Instant,
    artifact: Arc<LlmRawArtifact>,
}

#[derive(Debug, Clone)]
struct ClaimedArtifact {
    key: RawCommitKey,
    step_index: u32,
    version: u64,
}

#[derive(Debug, Clone)]
pub struct RawCommitClaims {
    shared_artifacts: Vec<Arc<LlmRawArtifact>>,
    raw_artifacts: Vec<LlmRawArtifact>,
    expected_steps: Vec<LlmRawStepKey>,
    claimed: Vec<ClaimedArtifact>,
}

impl RawCommitClaims {
    pub fn is_empty(&self) -> bool {
        self.claimed.is_empty()
    }

    pub fn raw_artifacts(&self) -> &[LlmRawArtifact] {
        &self.raw_artifacts
    }

    pub fn shared_artifacts(&self) -> &[Arc<LlmRawArtifact>] {
        &self.shared_artifacts
    }

    pub fn expected_steps(&self) -> &[LlmRawStepKey] {
        &self.expected_steps
    }
}

#[derive(Debug)]
struct PendingRawCommitRegistry {
    next_version: u64,
    ttl: Duration,
    max_turns: usize,
    entries: HashMap<RawCommitKey, HashMap<u32, PendingArtifact>>,
}

impl Default for PendingRawCommitRegistry {
    fn default() -> Self {
        Self::with_limits(DEFAULT_PENDING_RAW_COMMIT_TTL, DEFAULT_MAX_PENDING_RAW_COMMIT_TURNS)
    }
}

impl PendingRawCommitRegistry {
    fn with_limits(ttl: Duration, max_turns: usize) -> Self {
        Self { next_version: 0, ttl, max_turns: max_turns.max(1), entries: HashMap::new() }
    }

    fn prune_expired_at(&mut self, now: Instant) {
        let ttl = self.ttl;
        self.entries.retain(|_, rounds| {
            rounds.retain(|_, entry| now.saturating_duration_since(entry.inserted_at) < ttl);
            !rounds.is_empty()
        });
    }

    fn evict_if_over_capacity(&mut self, incoming_key: &RawCommitKey) {
        while self.entries.len() >= self.max_turns && !self.entries.contains_key(incoming_key) {
            let oldest_key = self
                .entries
                .iter()
                .filter_map(|(key, rounds)| {
                    rounds.values().map(|entry| entry.inserted_at).min().map(|ts| (key, ts))
                })
                .min_by_key(|(_, ts)| *ts)
                .map(|(key, _)| key.clone());
            match oldest_key {
                Some(key) => {
                    self.entries.remove(&key);
                }
                None => break,
            }
        }
    }

    pub fn register(
        &mut self,
        tenant: &TenantScope,
        project_id: Option<&str>,
        artifact: LlmRawArtifact,
    ) -> Result<()> {
        self.register_at(tenant, project_id, artifact, Instant::now())
    }

    fn register_at(
        &mut self,
        tenant: &TenantScope,
        project_id: Option<&str>,
        artifact: LlmRawArtifact,
        now: Instant,
    ) -> Result<()> {
        let project_id = required_project_id(project_id)?;
        if artifact.context.session_id.trim().is_empty() {
            bail!("raw LLM artifact requires a session id");
        }
        if artifact.context.turn_id.trim().is_empty() {
            bail!("raw LLM artifact requires a turn id");
        }
        for round in &artifact.rounds {
            if round.turn_id != artifact.context.turn_id {
                bail!("raw LLM artifact round turn id does not match its context");
            }
        }

        self.prune_expired_at(now);

        let key = RawCommitKey {
            tenant: tenant.clone(),
            project_id: project_id.to_string(),
            session_id: artifact.context.session_id.clone(),
            turn_id: artifact.context.turn_id.clone(),
        };
        self.evict_if_over_capacity(&key);

        let step_indices = artifact.rounds.iter().map(|round| round.step_index).collect::<Vec<_>>();
        let shared = Arc::new(artifact);
        let rounds = self.entries.entry(key).or_default();
        for step_index in step_indices {
            self.next_version = self.next_version.saturating_add(1).max(1);
            rounds.insert(
                step_index,
                PendingArtifact {
                    version: self.next_version,
                    inserted_at: now,
                    artifact: Arc::clone(&shared),
                },
            );
        }
        Ok(())
    }

    pub fn claim(
        &mut self,
        tenant: &TenantScope,
        project_id: Option<&str>,
        session_id: &str,
        finished_steps: &[(String, u32)],
    ) -> Result<RawCommitClaims> {
        self.claim_at(tenant, project_id, session_id, finished_steps, Instant::now())
    }

    fn claim_at(
        &mut self,
        tenant: &TenantScope,
        project_id: Option<&str>,
        session_id: &str,
        finished_steps: &[(String, u32)],
        now: Instant,
    ) -> Result<RawCommitClaims> {
        let project_id = required_project_id(project_id)?;
        self.prune_expired_at(now);
        let mut shared_artifacts: Vec<Arc<LlmRawArtifact>> = Vec::new();
        let mut raw_artifacts = Vec::new();
        let mut expected_steps = Vec::new();
        let mut claimed = Vec::new();
        for (turn_id, step_index) in finished_steps {
            let key = RawCommitKey {
                tenant: tenant.clone(),
                project_id: project_id.to_string(),
                session_id: session_id.to_string(),
                turn_id: turn_id.clone(),
            };
            let Some(entry) = self.entries.get(&key).and_then(|rounds| rounds.get(step_index))
            else {
                continue;
            };
            if !shared_artifacts.iter().any(|existing| Arc::ptr_eq(existing, &entry.artifact)) {
                shared_artifacts.push(Arc::clone(&entry.artifact));
                raw_artifacts.push((*entry.artifact).clone());
            }
            expected_steps.push(LlmRawStepKey::new(turn_id, *step_index)?);
            claimed.push(ClaimedArtifact { key, step_index: *step_index, version: entry.version });
        }
        Ok(RawCommitClaims { shared_artifacts, raw_artifacts, expected_steps, claimed })
    }

    pub fn acknowledge(&mut self, claims: &RawCommitClaims) {
        for claimed in &claims.claimed {
            let remove_turn = if let Some(rounds) = self.entries.get_mut(&claimed.key) {
                let is_claimed_version = rounds
                    .get(&claimed.step_index)
                    .is_some_and(|entry| entry.version == claimed.version);
                if is_claimed_version {
                    rounds.remove(&claimed.step_index);
                }
                rounds.is_empty()
            } else {
                false
            };
            if remove_turn {
                self.entries.remove(&claimed.key);
            }
        }
    }

    pub fn discard_turn(
        &mut self,
        tenant: &TenantScope,
        project_id: Option<&str>,
        session_id: &str,
        turn_id: &str,
    ) -> bool {
        let Ok(project_id) = required_project_id(project_id) else {
            return false;
        };
        let key = RawCommitKey {
            tenant: tenant.clone(),
            project_id: project_id.to_string(),
            session_id: session_id.to_string(),
            turn_id: turn_id.to_string(),
        };
        self.entries.remove(&key).is_some()
    }
}

fn required_project_id(project_id: Option<&str>) -> Result<&str> {
    project_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow::anyhow!("raw LLM artifact requires a project scope"))
}

static PENDING_RAW_COMMITS: LazyLock<Mutex<PendingRawCommitRegistry>> =
    LazyLock::new(|| Mutex::new(PendingRawCommitRegistry::default()));

pub fn register(
    tenant: &TenantScope,
    project_id: Option<&str>,
    artifact: LlmRawArtifact,
) -> Result<()> {
    PENDING_RAW_COMMITS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .register(tenant, project_id, artifact)
}

pub fn claim(
    tenant: &TenantScope,
    project_id: Option<&str>,
    session_id: &str,
    finished_steps: &[(String, u32)],
) -> Result<RawCommitClaims> {
    PENDING_RAW_COMMITS.lock().unwrap_or_else(|error| error.into_inner()).claim(
        tenant,
        project_id,
        session_id,
        finished_steps,
    )
}

pub fn acknowledge(claims: &RawCommitClaims) {
    PENDING_RAW_COMMITS.lock().unwrap_or_else(|error| error.into_inner()).acknowledge(claims);
}

pub fn discard_turn(
    tenant: &TenantScope,
    project_id: Option<&str>,
    session_id: &str,
    turn_id: &str,
) -> bool {
    PENDING_RAW_COMMITS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .discard_turn(tenant, project_id, session_id, turn_id)
}

/// Drops any uncommitted raw LLM artifacts for an interrupted or panicked stream turn.
#[derive(Debug)]
pub struct PendingTurnGuard {
    tenant: TenantScope,
    project_id: Option<String>,
    session_id: String,
    turn_id: String,
}

impl PendingTurnGuard {
    pub fn new(
        tenant: TenantScope,
        project_id: Option<String>,
        session_id: impl Into<String>,
        turn_id: impl Into<String>,
    ) -> Self {
        Self { tenant, project_id, session_id: session_id.into(), turn_id: turn_id.into() }
    }
}

impl Drop for PendingTurnGuard {
    fn drop(&mut self) {
        if !self.turn_id.trim().is_empty() && !self.session_id.trim().is_empty() {
            let _ = discard_turn(
                &self.tenant,
                self.project_id.as_deref(),
                &self.session_id,
                &self.turn_id,
            );
        }
    }
}

#[cfg(test)]
#[path = "raw_commit_tests.rs"]
mod raw_commit_tests;
