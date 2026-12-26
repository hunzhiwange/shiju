use serde::{Deserialize, Serialize};
use vw_api_transport::{ProjectId, common::TimestampMs};

use crate::{AgentSchedulerTaskPropertyChanges, AgentSchedulerTaskResolution, AgentSchedulerTaskType};

pub const TASK_BOARD_CREATE_DETAILS_METADATA_KEY: &str = "task_board.create_details";
pub const MAX_TASK_ATTACHMENT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_TASK_ATTACHMENTS: usize = 100;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentSchedulerTaskBoardCreateDetailsDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_color: Option<[u8; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_type: Option<AgentSchedulerTaskType>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub resolved: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<AgentSchedulerTaskResolution>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtask_phase: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_comment_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub child_task_ids: Vec<String>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub properties: AgentSchedulerTaskPropertyChanges,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskDetailDto {
    pub created_at_ms: TimestampMs,
    pub updated_at_ms: TimestampMs,
    #[serde(default)]
    pub task_type: AgentSchedulerTaskType,
    pub created_by: Option<String>,
    pub assignee: Option<String>,
    pub priority: Option<u32>,
    pub collaboration: AgentSchedulerTaskCollaborationDto,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<AgentSchedulerTaskReactionDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<AgentSchedulerTaskAttachmentDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicate_of_task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtask_phase: Option<u16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub child_task_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_agent: Option<String>,
    #[serde(default)]
    pub reply_session: AgentSchedulerTaskReplySession,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_active_turn_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSchedulerCopyTaskRequest {
    pub request_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentSchedulerCopyTaskResponse {
    pub task_id: String,
    pub tasks: Vec<crate::AgentSchedulerTaskBoardTaskDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskAttachmentDto {
    pub id: String,
    pub name: String,
    pub size_bytes: i64,
}

pub fn valid_task_attachment_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 255
        && !name.ends_with(['.', ' '])
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskReplySession {
    #[default]
    Missing,
    Idle,
    Busy,
    Unavailable,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentSchedulerTaskCollaborationDto {
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follower_ids: Option<Vec<String>>,
    pub comments: Vec<AgentSchedulerTaskCommentDto>,
    pub pull_requests: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub issue_links: Vec<AgentSchedulerTaskIssueLink>,
    #[serde(skip_serializing_if = "AgentSchedulerTaskTimeTracking::is_empty")]
    pub time_tracking: AgentSchedulerTaskTimeTracking,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentSchedulerTaskTimeTracking {
    pub revision: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at_ms: Option<TimestampMs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at_ms: Option<TimestampMs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimate_minutes: Option<u32>,
    #[serde(skip_serializing_if = "is_zero")]
    pub estimate_second_remainder: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remaining_minutes_override: Option<u32>,
    #[serde(skip_serializing_if = "is_zero")]
    pub remaining_second_remainder: u8,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub work_logs: Vec<AgentSchedulerTaskWorkLog>,
}

impl AgentSchedulerTaskTimeTracking {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    pub fn spent_minutes(&self) -> u64 {
        self.spent_seconds() / 60
    }

    pub fn remaining_minutes(&self) -> Option<u32> {
        self.remaining_seconds().map(|seconds| split_duration_seconds(seconds).0)
    }

    pub fn spent_seconds(&self) -> u64 {
        self.work_logs.iter()
            .filter(|log| log.agent_run_id.is_none())
            .map(AgentSchedulerTaskWorkLog::spent_seconds)
            .sum()
    }

    pub fn estimate_seconds(&self) -> Option<u64> {
        self.estimate_minutes
            .map(|minutes| duration_seconds(minutes, self.estimate_second_remainder))
    }

    pub fn remaining_override_seconds(&self) -> Option<u64> {
        self.remaining_minutes_override
            .map(|minutes| duration_seconds(minutes, self.remaining_second_remainder))
    }

    pub fn remaining_seconds(&self) -> Option<u64> {
        self.remaining_override_seconds().or_else(|| {
            self.estimate_seconds().map(|estimate| estimate.saturating_sub(self.spent_seconds()))
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskWorkLog {
    pub id: String,
    pub revision: u32,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_comment_id: Option<String>,
    pub started_at_ms: TimestampMs,
    pub spent_minutes: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub spent_second_remainder: u8,
    pub description: String,
    pub created_at_ms: TimestampMs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_manage: bool,
}

impl AgentSchedulerTaskWorkLog {
    pub fn spent_seconds(&self) -> u64 {
        duration_seconds(self.spent_minutes, self.spent_second_remainder)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerWorkLogsQuery {
    pub start_ms: TimestampMs,
    pub end_ms: TimestampMs,
    pub summary_start_ms: TimestampMs,
    pub summary_end_ms: TimestampMs,
    pub summary_split_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub include_ai: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerWorkLogEntry {
    pub task_id: String,
    pub task_title: String,
    pub archived: bool,
    pub log: AgentSchedulerTaskWorkLog,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerWorkLogsResponse {
    pub entries: Vec<AgentSchedulerWorkLogEntry>,
    pub summary_seconds: u64,
    pub summary_after_split_seconds: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentSchedulerTaskRemainingAdjustment {
    Auto,
    Keep,
    Set {
        minutes: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        second_remainder: u8,
    },
    Reduce {
        minutes: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        second_remainder: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSchedulerTaskWorkLogChange {
    pub id: String,
    pub expected_revision: Option<u32>,
    pub started_at_ms: TimestampMs,
    pub spent_minutes: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub spent_second_remainder: u8,
    pub description: String,
    pub remaining: AgentSchedulerTaskRemainingAdjustment,
}

pub const MAX_TASK_DURATION_SECONDS: u64 = u32::MAX as u64 * 60 + 59;

pub fn duration_seconds(minutes: u32, second_remainder: u8) -> u64 {
    u64::from(minutes) * 60 + u64::from(second_remainder)
}

pub fn split_duration_seconds(seconds: u64) -> (u32, u8) {
    let seconds = seconds.min(MAX_TASK_DURATION_SECONDS);
    ((seconds / 60) as u32, (seconds % 60) as u8)
}

pub fn split_optional_duration_seconds(seconds: Option<u64>) -> (Option<u32>, u8) {
    seconds.map_or((None, 0), |seconds| {
        let (minutes, remainder) = split_duration_seconds(seconds);
        (Some(minutes), remainder)
    })
}

fn is_zero(remainder: &u8) -> bool {
    *remainder == 0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentSchedulerTaskIssueLink {
    Task {
        task_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project_id: Option<ProjectId>,
    },
    Web {
        url: String,
        title: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskReactionDto {
    pub emoji: String,
    pub count: u32,
    pub reacted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskCommentDto {
    pub id: String,
    pub reply_to: Option<String>,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_comment: Option<AgentSchedulerTaskAgentCommentDto>,
    pub body: String,
    pub created_at_ms: TimestampMs,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub file_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_turn: Option<AgentSchedulerTaskAgentTurnDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_manage: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<AgentSchedulerTaskReactionDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskAgentCommentDto {
    pub agent: String,
    pub trigger_comment_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_binding: Option<vw_api_chat_identity::SessionAgentIdentity>,
}

pub const TASK_REPLY_PROFILE_PREFIX: &str = "profile:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskReplyMode {
    Start,
    Queue,
    Restart,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskReplyDelivery {
    /// Resume an owned CLI-local reply. Omit execution to reuse the last completed selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default)]
    pub agent: String,
    pub mode: AgentSchedulerTaskReplyMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_turn_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution: Option<AgentSchedulerTaskReplyOptions>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentSchedulerTaskReplyOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<crate::AcpNativeSelection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acp_model_source: Option<vw_api_acp_model::acp_model_source::AcpModelSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp_tool_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskReplyTarget {
    pub agent: Option<String>,
    pub session: AgentSchedulerTaskReplySession,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_turn_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AgentSchedulerTaskReplyTargetQuery {
    pub agent: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskAgentTurnStatus {
    Queued,
    Running,
    Completed,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskAgentTurnDto {
    pub agent: String,
    pub session_id: String,
    pub status: AgentSchedulerTaskAgentTurnStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_binding: Option<vw_api_chat_identity::SessionAgentIdentity>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub response: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution: Option<AgentSchedulerTaskReplyExecutionDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskReplyExecutionDto {
    /// Only returned to the owner of a completed CLI-local reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_backend: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<crate::AcpNativeSelection>,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub steps: Vec<AgentSchedulerTaskReplyStepDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskReplyStepDto {
    pub index: u32,
    pub completed: bool,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentSchedulerTaskDetailChange {
    SetReaction {
        emoji: String,
        reacted: bool,
    },
    SetCommentReaction {
        id: String,
        emoji: String,
        reacted: bool,
    },
    EditComment {
        id: String,
        body: String,
        expected_body: String,
    },
    DeleteComment {
        id: String,
    },
    SetThreadResolved {
        id: String,
        resolved: bool,
    },
    SetAssignee {
        assignee: String,
    },
    SetFollower {
        member_id: String,
        following: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        keep_viewer_following: bool,
    },
    SetPriority {
        priority: u32,
    },
    Comment {
        id: String,
        reply_to: Option<String>,
        body: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        file_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        delivery: Option<AgentSchedulerTaskReplyDelivery>,
    },
    StopReply {
        id: String,
    },
    DeleteAttachment {
        id: String,
    },
    SetStartDate {
        date: Option<String>,
    },
    SetDueDate {
        date: Option<String>,
    },
    SetTimeTracking {
        expected_revision: u32,
        started_at_ms: Option<TimestampMs>,
        ended_at_ms: Option<TimestampMs>,
        estimate_minutes: Option<u32>,
        #[serde(default, skip_serializing_if = "is_zero")]
        estimate_second_remainder: u8,
        remaining_minutes_override: Option<u32>,
        #[serde(default, skip_serializing_if = "is_zero")]
        remaining_second_remainder: u8,
    },
    SaveWorkLog {
        log: AgentSchedulerTaskWorkLogChange,
    },
    DeleteWorkLog {
        id: String,
        expected_revision: u32,
    },
    SetParent {
        parent_task_id: Option<String>,
    },
    SetSubtaskPhase {
        phase: Option<u16>,
    },
    SetDuplicateOf {
        original_task_id: Option<String>,
    },
    AddIssueLink {
        link: AgentSchedulerTaskIssueLink,
    },
    RemoveIssueLink {
        link: AgentSchedulerTaskIssueLink,
    },
    LinkPullRequest {
        url: String,
    },
    UnlinkPullRequest {
        url: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentSchedulerSubtaskChange {
    TaskType { task_type: AgentSchedulerTaskType },
    Status { status_key: String },
    Priority { priority: u32 },
    Assignee { assignee: String },
    Resolved { resolved: bool },
    Resolution { resolution: AgentSchedulerTaskResolution },
    Archive,
    Restore,
    Label { label_id: String, selected: bool },
    Module { module_id: String, selected: bool },
    AffectedVersion { release_id: String, selected: bool },
    Release { release_id: String, selected: bool },
    StartDate { date: Option<String> },
    DueDate { date: Option<String> },
    Parent { parent_task_id: Option<String> },
    Property { field_id: String, value: Option<crate::AgentSchedulerTaskPropertyValue> },
    Delete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSchedulerSubtaskBatchRequest {
    pub task_ids: Vec<String>,
    pub change: AgentSchedulerSubtaskChange,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSchedulerSubtaskBatchResponse {
    pub updated: Vec<String>,
    pub failed: std::collections::BTreeMap<String, String>,
}

impl AgentSchedulerTaskReplyOptions {
    pub fn validate_native_selection(&self) -> Result<(), &'static str> {
        crate::tasks::validate_native_selection(
            self.acp_native_selection.as_ref(),
            self.acp_model_source,
            self.model.is_some() || self.reasoning_effort.is_some(),
        )
    }
}
