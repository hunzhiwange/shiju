use serde::{Deserialize, Serialize};
use vw_api_transport::common::TimestampMs;

use crate::AgentSchedulerTaskPropertyChanges;

/// Initial task board details supplied in the scoped task create request metadata.
pub const TASK_BOARD_CREATE_DETAILS_METADATA_KEY: &str = "task_board.create_details";
pub const MAX_TASK_ATTACHMENT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_TASK_ATTACHMENTS: usize = 10;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentSchedulerTaskBoardCreateDetailsDto {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub resolved: bool,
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
    // None preserves local subscriptions for tasks without a shared follower list.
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remaining_minutes_override: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub work_logs: Vec<AgentSchedulerTaskWorkLog>,
}

impl AgentSchedulerTaskTimeTracking {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    pub fn spent_minutes(&self) -> u64 {
        self.work_logs.iter().map(|log| u64::from(log.spent_minutes)).sum()
    }

    pub fn remaining_minutes(&self) -> Option<u32> {
        self.remaining_minutes_override.or_else(|| {
            self.estimate_minutes.map(|estimate| {
                u64::from(estimate).saturating_sub(self.spent_minutes()) as u32
            })
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskWorkLog {
    pub id: String,
    pub revision: u32,
    pub author: String,
    pub started_at_ms: TimestampMs,
    pub spent_minutes: u32,
    pub description: String,
    pub created_at_ms: TimestampMs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_manage: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentSchedulerTaskRemainingAdjustment {
    Auto,
    Keep,
    Set { minutes: u32 },
    Reduce { minutes: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSchedulerTaskWorkLogChange {
    pub id: String,
    pub expected_revision: Option<u32>,
    pub started_at_ms: TimestampMs,
    pub spent_minutes: u32,
    pub description: String,
    pub remaining: AgentSchedulerTaskRemainingAdjustment,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentSchedulerTaskIssueLink {
    Task {
        task_id: String,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSchedulerTaskReplyMode {
    Start,
    Queue,
    Restart,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskReplyDelivery {
    pub agent: String,
    pub mode: AgentSchedulerTaskReplyMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_turn_id: Option<String>,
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
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub response: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution: Option<AgentSchedulerTaskReplyExecutionDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskReplyExecutionDto {
    pub duration_ms: u64,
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
        remaining_minutes_override: Option<u32>,
    },
    SaveWorkLog {
        log: AgentSchedulerTaskWorkLogChange,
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
    Status { status_key: String },
    Priority { priority: u32 },
    Assignee { assignee: String },
    Resolved { resolved: bool },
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
