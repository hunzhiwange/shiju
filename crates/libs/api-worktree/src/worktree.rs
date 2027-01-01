use vw_api_transport::common::TimestampMs;
use vw_api_transport::id::{ProjectId, WorktreeId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeStatus {
    Creating,
    Ready,
    Busy,
    Error,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorktreeDto {
    pub id: WorktreeId,
    pub project_id: ProjectId,
    pub name: String,
    pub branch: String,
    pub directory: String,
    pub status: WorktreeStatus,
    pub created_at_ms: TimestampMs,
    pub updated_at_ms: TimestampMs,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListWorktreesResponse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_directory: Option<String>,
    pub items: Vec<WorktreeDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateWorktreeRequest {
    pub name: String,
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_ref: Option<String>,
    #[serde(default)]
    pub checkout: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateWorktreeResponse {
    pub worktree: WorktreeDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct DeleteWorktreeRequest {
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResetWorktreeRequest {
    pub mode: ResetMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckoutWorktreeRequest {
    pub branch: String,
    #[serde(default)]
    pub create_if_missing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GetWorktreeResponse {
    pub worktree: WorktreeDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManagedWorktreeDto {
    pub worktree: WorktreeDto,
    pub title: String,
    pub sessions: Vec<WorktreeChatSummary>,
    pub protection_reasons: Vec<WorktreeProtectionReason>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeChatSummary {
    pub id: String,
    pub title: String,
    pub updated_at_ms: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeProtectionReason {
    Pinned,
    Busy,
    Initializing,
    Pool,
    Unknown,
    SharedRepository,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListManagedWorktreesResponse {
    pub items: Vec<ManagedWorktreeDto>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorktreeDeletionPreflight {
    pub fingerprint: String,
    pub expires_at_ms: u64,
    pub confirmation_required: bool,
    pub has_changes: bool,
    pub has_ignored_files: bool,
    pub protection_reasons: Vec<WorktreeProtectionReason>,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteManagedWorktreeRequest {
    pub fingerprint: String,
    #[serde(default)]
    pub confirmed: bool,
    #[serde(default)]
    pub confirm_ignored_loss: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorktreeCleanupCandidate {
    pub id: String,
    pub fingerprint: String,
    pub title: String,
    pub last_used_at_ms: u64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorktreeCleanupProtected {
    pub id: String,
    pub reasons: Vec<WorktreeProtectionReason>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorktreeCleanupProposal {
    pub candidates: Vec<WorktreeCleanupCandidate>,
    pub protected: Vec<WorktreeCleanupProtected>,
    pub remaining_excess: usize,
}
