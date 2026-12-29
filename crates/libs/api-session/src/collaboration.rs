//! Public collaboration wire types. Only CollaborationIntent is a dispatch input.
//! The gateway must still verify the visible message, catalog and delegation policy.
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollaborationMode {
    Direct,
    Plan,
}

/// Half-open UTF-8 byte range in the original body, including the leading @.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollaborationMention {
    pub key: String,
    pub label: String,
    pub start: usize,
    pub end: usize,
}

/// Order and multiplicity are significant, including for required planning participants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollaborationSelection {
    Mentions(Vec<CollaborationMention>),
    Keys(Vec<String>),
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct CollaborationIntent {
    pub body: String,
    pub mode: CollaborationMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<CollaborationSelection>,
}

impl CollaborationIntent {
    pub fn validate(&self) -> Result<(), CollaborationError> {
        use CollaborationError::InvalidInput;
        if self.body.trim().is_empty() {
            return Err(InvalidInput);
        }
        match &self.selection {
            None if self.mode == CollaborationMode::Plan => Ok(()),
            None => Err(InvalidInput),
            Some(CollaborationSelection::Keys(keys)) => {
                if keys.is_empty() || keys.iter().any(|key| key.trim().is_empty()) {
                    return Err(InvalidInput);
                }
                Ok(())
            }
            Some(CollaborationSelection::Mentions(mentions)) => {
                if mentions.is_empty() {
                    return Err(InvalidInput);
                }
                let mut end = 0;
                for mention in mentions {
                    if mention.start < end
                        || mention.key.trim().is_empty()
                        || !mention
                            .label
                            .strip_prefix('@')
                            .is_some_and(|name| !name.trim().is_empty())
                        || self.body.get(mention.start..mention.end) != Some(mention.label.as_str())
                    {
                        return Err(InvalidInput);
                    }
                    end = mention.end;
                }
                Ok(())
            }
        }
    }
}

impl<'de> Deserialize<'de> for CollaborationIntent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Missing is meaningful for planning. Explicit null is never a selection.
        fn present<'de, D: Deserializer<'de>>(
            d: D,
        ) -> Result<Option<CollaborationSelection>, D::Error> {
            CollaborationSelection::deserialize(d).map(Some)
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Input {
            body: String,
            mode: CollaborationMode,
            #[serde(default, deserialize_with = "present")]
            selection: Option<CollaborationSelection>,
        }
        let Input { body, mode, selection } = Input::deserialize(deserializer)?;
        let intent = Self { body, mode, selection };
        intent.validate().map_err(|_| serde::de::Error::custom("invalid_input"))?;
        Ok(intent)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollaborationError {
    InvalidInput,
    Denied,
    Ambiguous,
    InsufficientCapability,
    StaleVersion,
    Conflict,
    MissingEvidence,
    MissingContext,
    MissingModel,
    MissingProject,
    NoCandidates,
    ModelConflict,
    ApprovalTimeout,
    ToolFailed,
    BudgetExceeded,
    Cancelled,
    OwnershipLost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollaborationAction {
    Stop,
    OpenSession,
    ViewDetails,
    ViewEvidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollaborationModelSource {
    Inherited,
    Default,
    Forced,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollaborationAgent {
    pub key: String,
    pub display_name: String,
    pub runtime: String,
    pub effective_model: Option<String>,
    pub model_source: CollaborationModelSource,
    pub unavailable_reason: Option<CollaborationError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollaborationCatalog {
    pub agents: Vec<CollaborationAgent>,
    pub modes: Vec<CollaborationMode>,
    pub actions: Vec<CollaborationAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollaborationPhase {
    Plan,
    Delegate,
    Review,
    Revise,
    Implement,
    Verify,
    Summarize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollaborationStatus {
    Accepted,
    Queued,
    Running,
    Returned,
    Succeeded,
    Failed,
    Blocked,
    Cancelled,
    Interrupted,
}

/// Pin the exact predecessor attempt and artifact version, even across revisions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollaborationDependency {
    pub step_id: String,
    pub attempt: u64,
    pub version: u64,
}

/// Frozen plan before conditional revisions. Each phase determines its required
/// delivery. Only actual attempts may establish that a delivery exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollaborationPlanStep {
    pub key: CollaborationDependency,
    pub phase: CollaborationPhase,
    pub agent_key: String,
    pub dependencies: Vec<CollaborationDependency>,
    pub input: String,
    pub return_to: Option<String>,
}

/// Identified by (run_id, step_id, attempt). The child session is a navigation
/// target, absent for main-agent work. Summaries and references must be public.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollaborationAttempt {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plan: Vec<CollaborationPlanStep>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub awaiting_approval: bool,
    pub step_id: String,
    pub attempt: u64,
    pub version: u64,
    pub phase: CollaborationPhase,
    pub dependencies: Vec<CollaborationDependency>,
    pub agent_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<u64>,
    pub status: CollaborationStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at_ms: Option<u64>,
    pub summary: String,
    pub evidence_refs: Vec<String>,
    pub actions: Vec<CollaborationAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CollaborationError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollaborationRun {
    pub parent_session_id: String,
    pub parent_message_id: String,
    pub request_id: String,
    pub run_id: String,
    /// Monotonic persisted run version, independent of SSE replay cursors.
    pub seq: u64,
    pub plan_version: u64,
    pub status: CollaborationStatus,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at_ms: Option<u64>,
    pub summary: String,
    pub actions: Vec<CollaborationAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CollaborationError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollaborationSnapshot {
    #[serde(flatten)]
    pub run: CollaborationRun,
    pub attempts: Vec<CollaborationAttempt>,
}

/// chat.collaboration carries one committed change. Upsert complete attempts
/// by (step_id, attempt) only for the next seq, fetching a snapshot on gaps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollaborationDelta {
    #[serde(flatten)]
    pub run: CollaborationRun,
    pub changed_attempts: Vec<CollaborationAttempt>,
}
