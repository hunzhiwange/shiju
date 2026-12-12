use permission_types::Ruleset;
use snapshot_types::FileDiff;
use serde::{Deserialize, Serialize};

const PENDING_FIRST_RESPONSE_SLUG_PREFIX: &str = "pending-first-response:";
const AGENT_TOOL_SLUG_PREFIX: &str = "agent-tool:";
const PLAN_RUN_SLUG_PREFIX: &str = "plan-run:";
const VISIBLE_TASK_SLUG_PREFIX: &str = "visible-task:";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Summary {
    pub additions: i64,
    pub deletions: i64,
    pub files: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diffs: Option<Vec<FileDiff>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareInfo {
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeInfo {
    pub created: u64,
    pub updated: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compacting: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevertInfo {
    #[serde(rename = "messageID")]
    pub message_id: String,
    #[serde(rename = "partID")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub id: String,
    pub slug: String,
    #[serde(rename = "projectID")]
    pub project_id: String,
    pub directory: String,
    #[serde(rename = "parentID")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<Summary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share: Option<ShareInfo>,
    pub title: String,
    pub version: String,
    pub time: TimeInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission: Option<Ruleset>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revert: Option<RevertInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fork_execution_started: Option<bool>,
}

impl Info {
    pub fn mark_first_response_pending(&mut self) {
        if !self.is_first_response_pending() {
            self.slug.insert_str(0, PENDING_FIRST_RESPONSE_SLUG_PREFIX);
        }
    }

    pub fn is_first_response_pending(&self) -> bool {
        self.slug.starts_with(PENDING_FIRST_RESPONSE_SLUG_PREFIX)
    }

    pub fn source_slug(&self) -> &str {
        self.slug.strip_prefix(PENDING_FIRST_RESPONSE_SLUG_PREFIX).unwrap_or(&self.slug)
    }

    pub fn clear_first_response_pending(&mut self) {
        if self.is_first_response_pending() {
            self.slug.drain(..PENDING_FIRST_RESPONSE_SLUG_PREFIX.len());
        }
    }

    pub fn mark_agent_tool(&mut self) {
        if !self.is_agent_tool() {
            let source_offset = self.slug.len() - self.source_slug().len();
            self.slug.insert_str(source_offset, AGENT_TOOL_SLUG_PREFIX);
        }
    }

    pub fn is_agent_tool(&self) -> bool {
        self.source_slug().starts_with(AGENT_TOOL_SLUG_PREFIX)
    }

    pub fn plan_run_slug(slug: &str) -> String {
        if let Some(source) = slug.strip_prefix(PENDING_FIRST_RESPONSE_SLUG_PREFIX) {
            format!("{PENDING_FIRST_RESPONSE_SLUG_PREFIX}{}", Self::plan_run_slug(source))
        } else if slug.starts_with(PLAN_RUN_SLUG_PREFIX) {
            slug.to_string()
        } else {
            format!("{PLAN_RUN_SLUG_PREFIX}{slug}")
        }
    }

    pub fn is_plan_run(&self) -> bool {
        self.source_slug().starts_with(PLAN_RUN_SLUG_PREFIX)
    }

    pub fn is_user_navigable(&self) -> bool {
        !self.is_first_response_pending() && !self.is_agent_tool() && !self.is_plan_run()
    }

    pub fn visible_task_slug(slug: &str) -> String {
        if let Some(source) = slug.strip_prefix(PENDING_FIRST_RESPONSE_SLUG_PREFIX) {
            format!("{PENDING_FIRST_RESPONSE_SLUG_PREFIX}{}", Self::visible_task_slug(source))
        } else if slug.starts_with(VISIBLE_TASK_SLUG_PREFIX) {
            slug.to_string()
        } else {
            format!("{VISIBLE_TASK_SLUG_PREFIX}{slug}")
        }
    }

    pub fn is_visible_task(&self) -> bool {
        self.source_slug().starts_with(VISIBLE_TASK_SLUG_PREFIX)
    }
}

#[cfg(test)]
#[path = "info_tests.rs"]
mod info_tests;
