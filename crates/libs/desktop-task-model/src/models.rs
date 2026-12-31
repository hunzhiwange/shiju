use crate::workflow::{TaskStateMachine, TaskTransitionError, TaskTransitionIntent};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use vw_api_chat_identity::ReasoningEffortDto;
pub use vw_api_agent_scheduler::{
    AcpNativeSelection, validate_task_native_selection,
    AgentSchedulerTaskResolution as TaskResolution, AgentSchedulerTaskType as TaskType,
    TASK_MODEL_ACP_NATIVE,
};
pub const TASK_AGENT_MAIN: &str = "main";
pub const CLAUDE_DEFAULT_MODEL_ALIAS: &str = "default";
pub const CLAUDE_SUPPORTED_MODEL_ALIASES: &[&str] =
    &[CLAUDE_DEFAULT_MODEL_ALIAS, "sonnet", "opus", "haiku"];


pub fn normalize_task_model_input(model: &str) -> String {
    model.trim().to_owned()
}

pub fn claude_model_alias(model: &str) -> Option<&'static str> {
    match model.trim().to_ascii_lowercase().as_str() {
        "" | CLAUDE_DEFAULT_MODEL_ALIAS => Some(CLAUDE_DEFAULT_MODEL_ALIAS),
        "sonnet" => Some("sonnet"),
        "opus" => Some("opus"),
        "haiku" => Some("haiku"),
        _ => None,
    }
}

pub fn normalize_task_acp_agent_input(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }

    match trimmed.to_ascii_lowercase().as_str() {
        "default" | "acp" | "acp 智能体" | "acp 网关" | "内置执行器" | "internal" => None,
        _ => Some(trimmed.to_string()),
    }
}

pub fn legacy_executor_to_task_acp_agent(executor: TaskExecutorBackend) -> Option<String> {
    match executor {
        TaskExecutorBackend::Internal => None,
        TaskExecutorBackend::OpenCode => Some("opencode".to_string()),
        TaskExecutorBackend::Claude => Some("claude".to_string()),
        TaskExecutorBackend::Codex => Some("codex".to_string()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TaskExecutorBackend {
    #[default]
    Internal,
    OpenCode,
    Claude,
    Codex,
}

impl TaskExecutorBackend {
    pub fn all() -> [TaskExecutorBackend; 4] {
        [
            TaskExecutorBackend::Internal,
            TaskExecutorBackend::OpenCode,
            TaskExecutorBackend::Claude,
            TaskExecutorBackend::Codex,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            TaskExecutorBackend::Internal => "ACP 智能体",
            TaskExecutorBackend::OpenCode => "OpenCode",
            TaskExecutorBackend::Claude => "Claude Code",
            TaskExecutorBackend::Codex => "Codex CLI",
        }
    }

    pub fn id(&self) -> &'static str {
        match self {
            TaskExecutorBackend::Internal => "internal",
            TaskExecutorBackend::OpenCode => "opencode",
            TaskExecutorBackend::Claude => "claude",
            TaskExecutorBackend::Codex => "codex",
        }
    }

    pub fn from_id(s: &str) -> Option<TaskExecutorBackend> {
        match s {
            "internal" | "Internal" | "内置执行器" | "ACP 智能体" | "ACP 网关" | "acp_gateway" => {
                Some(TaskExecutorBackend::Internal)
            }
            "opencode" | "OpenCode" => Some(TaskExecutorBackend::OpenCode),
            "claude" | "Claude" | "Claude Code" => Some(TaskExecutorBackend::Claude),
            "codex" | "Codex" | "Codex CLI" => Some(TaskExecutorBackend::Codex),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskImportRecord {
    /// Missing keeps the selection, explicit null resets to the backend default.
    pub acp_native_selection: Option<Option<AcpNativeSelection>>,
    pub priority: Option<u32>,
    pub prompt: String,
    pub model: Option<String>,
    pub agent: Option<String>,
    pub acp_agent: Option<String>,
    pub reasoning_effort: Option<ReasoningEffortDto>,
}

fn parse_import_reasoning_effort(
    value: Option<&str>,
) -> Result<Option<ReasoningEffortDto>, String> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    serde_json::from_value(serde_json::Value::String(value.to_ascii_lowercase()))
        .map(Some)
        .map_err(|_| format!("非法 reasoning_effort 值: {value}"))
}

fn parse_import_reasoning_effort_value(
    value: Option<&serde_json::Value>,
) -> Result<Option<ReasoningEffortDto>, String> {
    match value {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(value)) => parse_import_reasoning_effort(Some(value)),
        Some(_) => Err("非法 reasoning_effort 值: 必须是字符串或 null".to_string()),
    }
}

impl TaskImportRecord {
    fn validate_native_selection(self) -> Result<Self, String> {
        if let Some(Some(selection)) = &self.acp_native_selection {
            vw_api_agent_scheduler::validate_task_native_selection(
                selection,
                self.model.as_deref(),
                self.acp_agent.as_deref(),
                self.reasoning_effort.is_some(),
            )?;
        }
        Ok(self)
    }
}

// Native JSON in CSV contains commas and double quotes. Decode quoted cells before serde.
fn native_import_cells(line: &str, delimiter: char) -> Result<Vec<String>, String> {
    let mut cells = Vec::new();
    let mut rest = line;
    loop {
        let trimmed = rest.trim_start_matches(' ');
        if let Some(quoted) = trimmed.strip_prefix('"') {
            let mut cell = String::new();
            rest = quoted;
            loop {
                let (segment, tail) = rest.split_once('"')
                    .ok_or_else(|| "invalid quoted import field".to_owned())?;
                cell.push_str(segment);
                if let Some(next) = tail.strip_prefix('"') {
                    cell.push('"');
                    rest = next;
                } else {
                    rest = tail.trim_start_matches(' ');
                    break;
                }
            }
            cells.push(cell);
            if rest.is_empty() {
                break;
            }
            rest = rest.strip_prefix(delimiter)
                .ok_or_else(|| "invalid quoted import field".to_owned())?;
        } else if let Some((cell, tail)) = rest.split_once(delimiter) {
            cells.push(cell.trim().to_owned());
            rest = tail;
        } else {
            cells.push(rest.trim().to_owned());
            break;
        }
    }
    Ok(cells)
}

pub fn parse_task_import_content(content: &str) -> Result<Vec<TaskImportRecord>, String> {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(content) {
        let items = value.as_array().ok_or_else(|| "JSON 导入内容必须是数组".to_string())?;
        return items
            .iter()
            .map(|item| {
                let object = item
                    .as_object()
                    .ok_or_else(|| "JSON 导入数组的每一项必须是对象".to_string())?;
                let string = |key: &str| {
                    object
                        .get(key)
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .map(str::to_string)
                };
                let selection = object.get("acp_native_selection").cloned()
                    .map(serde_json::from_value).transpose()
                    .map_err(|_| "invalid acp_native_selection".to_owned())?;
                TaskImportRecord {
                    acp_native_selection: selection,
                    priority: object
                        .get("priority")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|value| u32::try_from(value).ok()),
                    prompt: string("prompt").unwrap_or_default(),
                    model: string("model"),
                    agent: string("agent"),
                    acp_agent: string("acp_agent"),
                    reasoning_effort: parse_import_reasoning_effort_value(
                        object.get("reasoning_effort"),
                    )?,
                }.validate_native_selection()
            })
            .collect();
    }

    let mut lines = content.lines();
    let header = lines.next().ok_or_else(|| "导入内容为空".to_string())?;
    let delimiter = if header.contains('\t') { '\t' } else { ',' };
    let headers = header
        .split(delimiter)
        .map(|value| value.trim().trim_matches('"').to_ascii_lowercase())
        .collect::<Vec<_>>();
    let column =
        |names: &[&str]| headers.iter().position(|header| names.contains(&header.as_str()));
    let prompt_idx =
        column(&["prompt", "提示词"]).ok_or_else(|| "导入内容缺少 prompt 字段".to_string())?;
    let priority_idx = column(&["priority", "优先级"]);
    let model_idx = column(&["model", "模型"]);
    let agent_idx = column(&["agent", "代理"]);
    let acp_agent_idx = column(&["acp_agent", "智能体", "acp智能体"]);
    let native_idx = column(&["acp_native_selection"]);
    let reasoning_effort_idx = column(&["reasoning_effort", "推理强度"]);
    lines
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let cells = if native_idx.is_some() {
                native_import_cells(line, delimiter)?
            } else {
                line.split(delimiter)
                    .map(|value| value.trim().trim_matches('"').to_owned())
                    .collect()
            };
            let cell = |index: Option<usize>| index.and_then(|index| cells.get(index).map(String::as_str));
            TaskImportRecord {
                acp_native_selection: cell(native_idx).filter(|value| !value.is_empty())
                    .map(serde_json::from_str).transpose()
                    .map_err(|_| "invalid acp_native_selection".to_owned())?,
                priority: cell(priority_idx).and_then(|value| value.parse().ok()),
                prompt: cell(Some(prompt_idx)).unwrap_or_default().to_string(),
                model: cell(model_idx)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string),
                agent: cell(agent_idx)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string),
                acp_agent: cell(acp_agent_idx)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string),
                reasoning_effort: parse_import_reasoning_effort(cell(reasoning_effort_idx))?,
            }.validate_native_selection()
        })
        .collect()
}

pub const MAX_CUSTOM_STATUS_KEY_LEN: usize = 128;
pub const MAX_INTERNED_CUSTOM_STATUSES: usize = 256;

fn builtin_custom_status_key(key: &str) -> Option<&'static str> {
    use std::collections::HashSet;
    use std::sync::LazyLock;

    static BUILTIN_KEYS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
        let mut set = HashSet::new();
        for workflow in crate::workflow::builtin_task_workflows() {
            for definition in workflow.statuses {
                if let TaskStatus::Custom(static_key) = definition.status {
                    set.insert(static_key);
                }
            }
        }
        set
    });

    BUILTIN_KEYS.get(key).copied()
}

#[cfg(any(test, feature = "test-support"))]
pub fn try_intern_status_key_in(
    set: &mut std::collections::HashSet<&'static str>,
    key: &str,
    max_entries: usize,
) -> Option<&'static str> {
    intern_status_key_in(set, key, max_entries)
}

fn intern_status_key_in(
    set: &mut std::collections::HashSet<&'static str>,
    key: &str,
    max_entries: usize,
) -> Option<&'static str> {
    if key.is_empty() || key.len() > MAX_CUSTOM_STATUS_KEY_LEN || key.chars().any(char::is_control)
    {
        return None;
    }
    if let Some(existing) = set.get(key) {
        return Some(existing);
    }
    if set.len() >= max_entries {
        return None;
    }
    let leaked: &'static str = Box::leak(key.to_owned().into_boxed_str());
    set.insert(leaked);
    Some(leaked)
}

fn intern_status_key(key: &str) -> Option<&'static str> {
    use std::collections::HashSet;
    use std::sync::{LazyLock, Mutex};

    if let Some(static_key) = builtin_custom_status_key(key) {
        return Some(static_key);
    }

    static INTERNED: LazyLock<Mutex<HashSet<&'static str>>> =
        LazyLock::new(|| Mutex::new(HashSet::new()));

    let mut set = INTERNED.lock().expect("status key interner mutex poisoned");
    intern_status_key_in(&mut set, key, MAX_INTERNED_CUSTOM_STATUSES)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TaskStatus {
    #[default]
    Pool,
    Pending,
    Running,
    Failed,
    Paused,
    CodeComplete,
    PrSubmitted,
    Completed,
    Archived,
    Custom(&'static str),
}

impl TaskStatus {
    pub fn all() -> [TaskStatus; 9] {
        let definitions = crate::workflow::default_task_workflow_statuses();
        let mut statuses = [TaskStatus::Pool; 9];
        for (slot, definition) in statuses.iter_mut().zip(definitions.iter()) {
            *slot = definition.status;
        }
        statuses
    }

    pub fn all_for_workflow_id(workflow_id: &str) -> Vec<TaskStatus> {
        crate::workflow::task_workflow_by_id(workflow_id)
            .or_else(|| {
                crate::workflow::task_workflow_by_id(crate::workflow::DEFAULT_TASK_WORKFLOW_ID)
            })
            .map(|workflow| {
                workflow.statuses.into_iter().map(|definition| definition.status).collect()
            })
            .unwrap_or_else(|| Self::all().to_vec())
    }

    pub fn label(&self) -> &'static str {
        if let TaskStatus::Custom(key) = self {
            return key;
        }
        crate::workflow::default_task_workflow_statuses()
            .iter()
            .find(|definition| definition.status == *self)
            .map(|definition| definition.label)
            .unwrap_or_default()
    }

    pub fn label_for_workflow_id(&self, workflow_id: &str) -> String {
        crate::workflow::task_workflow_by_id(workflow_id)
            .or_else(|| {
                crate::workflow::task_workflow_by_id(crate::workflow::DEFAULT_TASK_WORKFLOW_ID)
            })
            .and_then(|workflow| {
                workflow.status_definition(*self).map(|definition| definition.label.clone())
            })
            .unwrap_or_else(|| self.label().to_string())
    }

    pub fn next(&self) -> Option<TaskStatus> {
        crate::workflow::default_task_workflow().next_status(*self)
    }

    pub fn next_for_workflow_id(&self, workflow_id: &str) -> Option<TaskStatus> {
        if let Some(workflow) = crate::workflow::task_workflow_by_id(workflow_id).or_else(|| {
            crate::workflow::task_workflow_by_id(crate::workflow::DEFAULT_TASK_WORKFLOW_ID)
        }) && workflow.status_definition(*self).is_some()
        {
            return workflow.next_status(*self);
        }
        self.next()
    }

    pub fn parse_key(s: &str) -> Option<TaskStatus> {
        match s {
            "pool" | "Pool" => Some(TaskStatus::Pool),
            "pending" | "Pending" => Some(TaskStatus::Pending),
            "running" | "Running" => Some(TaskStatus::Running),
            "failed" | "Failed" => Some(TaskStatus::Failed),
            "paused" | "Paused" => Some(TaskStatus::Paused),
            "code_complete" | "CodeComplete" | "CodeReview" => Some(TaskStatus::CodeComplete),
            "pr_submitted" | "PrSubmitted" => Some(TaskStatus::PrSubmitted),
            "completed" | "Completed" => Some(TaskStatus::Completed),
            "archived" | "Archived" => Some(TaskStatus::Archived),
            "" => None,
            other => intern_status_key(other).map(TaskStatus::Custom),
        }
    }

    pub fn to_string_key(&self) -> &'static str {
        if let TaskStatus::Custom(key) = self {
            return key;
        }
        crate::workflow::default_task_workflow_statuses()
            .iter()
            .find(|definition| definition.status == *self)
            .map(|definition| definition.key)
            .unwrap_or_default()
    }

    fn serde_name(&self) -> &'static str {
        match self {
            TaskStatus::Pool => "Pool",
            TaskStatus::Pending => "Pending",
            TaskStatus::Running => "Running",
            TaskStatus::Failed => "Failed",
            TaskStatus::Paused => "Paused",
            TaskStatus::CodeComplete => "CodeComplete",
            TaskStatus::PrSubmitted => "PrSubmitted",
            TaskStatus::Completed => "Completed",
            TaskStatus::Archived => "Archived",
            TaskStatus::Custom(key) => key,
        }
    }
}

impl Serialize for TaskStatus {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.serde_name())
    }
}

impl<'de> Deserialize<'de> for TaskStatus {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct TaskStatusVisitor;

        impl serde::de::Visitor<'_> for TaskStatusVisitor {
            type Value = TaskStatus;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a task status key string")
            }

            fn visit_str<E>(self, value: &str) -> Result<TaskStatus, E>
            where
                E: serde::de::Error,
            {
                if value.is_empty() {
                    return Err(E::custom("empty task status key is not allowed"));
                }
                TaskStatus::parse_key(value)
                    .ok_or_else(|| E::custom("unsupported custom task status key"))
            }
        }

        deserializer.deserialize_str(TaskStatusVisitor)
    }
}

fn now_ms() -> u64 {
    runtime_time::now_ms()
}

fn generate_task_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskLogEntry {
    #[serde(skip)]
    pub localized_message: Option<desktop_i18n::format::Message>,
    pub timestamp_ms: u64,
    pub status_from: Option<TaskStatus>,
    pub status_to: Option<TaskStatus>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_change: Option<TaskLogTitleChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field_changes: Option<TaskLogFieldChanges>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskLogTitleChange {
    pub seq_no: i64,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskLogFieldChanges {
    pub seq_no: i64,
    pub details: vw_api_agent_scheduler::AgentSchedulerTaskFieldChangesDto,
}

impl TaskLogEntry {
    pub fn new_status_change(from: TaskStatus, to: TaskStatus) -> Self {
        Self {
            localized_message: None,
            timestamp_ms: now_ms(),
            status_from: Some(from),
            status_to: Some(to),
            message: format!("状态变更: {} → {}", from.label(), to.label()),
            title_change: None,
            field_changes: None,
        }
    }

    pub fn new_message(message: String) -> Self {
        Self {
            localized_message: None,
            timestamp_ms: now_ms(),
            status_from: None,
            status_to: None,
            message,
            title_change: None,
            field_changes: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskVersionField {
    Affected,
    Release,
}

impl TaskVersionField {
    pub const ALL: [Self; 2] = [Self::Affected, Self::Release];

    pub fn label(self) -> &'static str {
        match self {
            Self::Affected => "影响版本",
            Self::Release => "发布",
        }
    }

    pub fn add_label(self) -> &'static str {
        match self {
            Self::Affected => "添加影响版本",
            Self::Release => "添加发布版本",
        }
    }

    pub fn initial_status(self) -> vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus {
        use vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus::{Released, Unreleased};
        match self {
            Self::Affected => Released,
            Self::Release => Unreleased,
        }
    }

    pub fn metadata_key(self) -> &'static str {
        match self {
            Self::Affected => vw_api_agent_scheduler::TASK_AFFECTED_VERSION_IDS_METADATA_KEY,
            Self::Release => vw_api_agent_scheduler::TASK_RELEASE_IDS_METADATA_KEY,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<AcpNativeSelection>,
    pub id: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resolved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<TaskResolution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub label_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub module_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected_version_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub release_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub properties: vw_api_agent_scheduler::AgentSchedulerTaskPropertyValues,
    pub priority: u32,
    pub assignee: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follower_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pull_requests: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assigned_team: Option<String>,
    pub model: String,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub acp_agent: Option<String>,
    #[serde(default)]
    pub reasoning_effort: Option<ReasoningEffortDto>,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_color: Option<[u8; 3]>,
    pub prompt: String,
    #[serde(default)]
    pub task_type: TaskType,
    pub status: TaskStatus,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub logs: Vec<TaskLogEntry>,
    pub order: u32,
    pub deleted: bool,
    pub archived: bool,
    #[serde(default)]
    pub auto_promote_delay_ms: Option<u64>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub pause_reason: Option<String>,
    #[serde(default)]
    pub retry_count: u32,
    #[serde(default = "now_ms")]
    pub last_active_at_ms: u64,
    #[serde(default)]
    pub execution_started_at_ms: Option<u64>,
    #[serde(default)]
    pub last_execution_duration_ms: Option<u64>,
    #[serde(default)]
    pub merge_source_branch: Option<String>,
    #[serde(default)]
    pub merge_target_branch: Option<String>,
    #[serde(default)]
    pub selected_worktree_slot_id: Option<String>,
    #[serde(default)]
    pub selected_worktree_path: Option<String>,
    #[serde(default)]
    pub selected_worktree_branch: Option<String>,
}

impl Default for Task {
    fn default() -> Self {
        Self {
            id: generate_task_id(),
            resolved: false,
            resolution: None,
            resolved_at_ms: None,
            label_ids: Vec::new(),
            module_ids: Vec::new(),
            affected_version_ids: Vec::new(),
            release_ids: Vec::new(),
            properties: Default::default(),
            priority: 999,
            assignee: "VibeWindow".to_string(),
            created_by: None,
            follower_ids: None,
            start_date: None,
            due_date: None,
            pull_requests: Vec::new(),
            scheduled_at: None,
            assigned_team: None,
            model: String::new(),
            agent: Some(TASK_AGENT_MAIN.to_string()),
            acp_agent: None,
            acp_native_selection: None,
            reasoning_effort: None,
            description: String::new(),
            title_color: None,
            prompt: String::new(),
            task_type: TaskType::default(),
            status: TaskStatus::Pool,
            created_at_ms: now_ms(),
            updated_at_ms: now_ms(),
            logs: Vec::new(),
            order: 0,
            deleted: false,
            archived: false,
            auto_promote_delay_ms: None,
            last_error: None,
            pause_reason: None,
            retry_count: 0,
            last_active_at_ms: now_ms(),
            execution_started_at_ms: None,
            last_execution_duration_ms: None,
            merge_source_branch: None,
            merge_target_branch: None,
            selected_worktree_slot_id: None,
            selected_worktree_path: None,
            selected_worktree_branch: None,
        }
    }
}

impl Task {
    pub fn set_acp_agent(&mut self, agent: Option<String>) {
        if self.acp_agent != agent {
            self.acp_native_selection = None;
        }
        self.acp_agent = agent;
    }

    pub fn apply_native_selection(&mut self, patch: Option<Option<AcpNativeSelection>>) {
        if let Some(selection) = patch {
            if let Some(native) = &selection {
                self.acp_agent = Some(native.backend.clone());
                self.model = TASK_MODEL_ACP_NATIVE.to_owned();
                self.reasoning_effort = None;
            }
            self.acp_native_selection = selection;
        }
    }

    pub fn resolution(&self) -> TaskResolution {
        self.resolution.unwrap_or_else(|| self.resolved.into())
    }

    pub fn version_ids(&self, field: TaskVersionField) -> &[String] {
        match field {
            TaskVersionField::Affected => &self.affected_version_ids,
            TaskVersionField::Release => &self.release_ids,
        }
    }

    pub fn version_ids_mut(&mut self, field: TaskVersionField) -> &mut Vec<String> {
        match field {
            TaskVersionField::Affected => &mut self.affected_version_ids,
            TaskVersionField::Release => &mut self.release_ids,
        }
    }

    pub fn new(priority: u32) -> Self {
        let now = now_ms();
        Self {
            id: generate_task_id(),
            resolved: false,
            resolution: None,
            resolved_at_ms: None,
            label_ids: Vec::new(),
            module_ids: Vec::new(),
            affected_version_ids: Vec::new(),
            release_ids: Vec::new(),
            properties: Default::default(),
            priority,
            assignee: "VibeWindow".to_string(),
            created_by: None,
            follower_ids: None,
            start_date: None,
            due_date: None,
            pull_requests: Vec::new(),
            scheduled_at: None,
            assigned_team: None,
            model: String::new(),
            agent: Some(TASK_AGENT_MAIN.to_string()),
            acp_agent: None,
            acp_native_selection: None,
            reasoning_effort: None,
            description: String::new(),
            title_color: None,
            prompt: String::new(),
            task_type: TaskType::default(),
            status: TaskStatus::Pool,
            created_at_ms: now,
            updated_at_ms: now,
            logs: vec![TaskLogEntry {
                localized_message: Some(desktop_i18n::format::Message::new("任务创建", vec![])),
                ..TaskLogEntry::new_message("任务创建".to_string())
            }],
            order: 0,
            deleted: false,
            archived: false,
            auto_promote_delay_ms: None,
            last_error: None,
            pause_reason: None,
            retry_count: 0,
            last_active_at_ms: now,
            execution_started_at_ms: None,
            last_execution_duration_ms: None,
            merge_source_branch: None,
            merge_target_branch: None,
            selected_worktree_slot_id: None,
            selected_worktree_path: None,
            selected_worktree_branch: None,
        }
    }

    pub fn set_status(&mut self, new_status: TaskStatus) {
        let old_status = self.status;
        let now = now_ms();
        self.status = new_status;
        self.updated_at_ms = now;
        self.last_active_at_ms = now;
        if new_status != TaskStatus::Failed {
            self.last_error = None;
        }
        if new_status != TaskStatus::Paused {
            self.pause_reason = None;
        }
        self.logs.push(TaskLogEntry::new_status_change(old_status, new_status));
    }

    pub fn apply_task_transition(
        &mut self,
        new_status: TaskStatus,
        intent: TaskTransitionIntent,
    ) -> Result<(), TaskTransitionError> {
        let machine = TaskStateMachine::default_lifecycle();
        if let Err(error) = machine.validate_transition(self.status, new_status, intent) {
            self.add_localized_log("状态转移被状态机拒绝: %s", vec![error.to_string().into()]);
            return Err(error);
        }
        self.set_status(new_status);
        Ok(())
    }

    pub fn add_localized_log(
        &mut self,
        source: &str,
        arguments: Vec<desktop_i18n::format::Argument>,
    ) {
        let message = desktop_i18n::format::Message::new(source, arguments);
        let rendered = message
            .render(desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese))
            .expect("valid task log template");
        self.add_log(rendered);
        if let Some(entry) = self.logs.last_mut() {
            entry.localized_message = Some(message);
        }
    }

    pub fn add_log(&mut self, message: String) {
        let now = now_ms();
        self.logs.push(TaskLogEntry::new_message(message));
        self.updated_at_ms = now;
        self.last_active_at_ms = now;
    }

    pub fn start_execution(&mut self, trigger_log: String) -> Result<(), TaskTransitionError> {
        let machine = TaskStateMachine::default_lifecycle();
        if let Err(error) = machine.validate_transition(
            self.status,
            TaskStatus::Running,
            TaskTransitionIntent::StartExecution,
        ) {
            self.add_localized_log("拒绝开始执行: %s", vec![error.to_string().into()]);
            return Err(error);
        }
        if self.last_error.is_some() {
            self.retry_count = self.retry_count.saturating_add(1);
            self.add_localized_log("进入重试，第 %u 次", vec![self.retry_count.into()]);
        }
        self.pause_reason = None;
        self.merge_source_branch = None;
        self.execution_started_at_ms = Some(now_ms());
        self.set_status(TaskStatus::Running);
        self.add_log(trigger_log);
        Ok(())
    }

    pub fn start_merge_execution(&mut self, trigger_log: String) {
        let now = now_ms();
        self.pause_reason = None;
        self.execution_started_at_ms = Some(now);
        self.updated_at_ms = now;
        self.last_active_at_ms = now;
        self.add_log(trigger_log);
    }

    pub fn should_auto_merge(&self) -> bool {
        self.merge_source_branch.as_deref().is_some_and(|value| !value.trim().is_empty())
            && self.merge_target_branch.as_deref().is_some_and(|value| !value.trim().is_empty())
    }

    pub fn mark_execution_failed(&mut self, error: String) {
        self.last_error = Some(error.clone());
        if let Some(started_at) = self.execution_started_at_ms {
            self.last_execution_duration_ms = Some(now_ms().saturating_sub(started_at));
        }
        self.execution_started_at_ms = None;
        self.set_status(TaskStatus::Failed);
        self.add_localized_log("失败原因: %s", vec![error.into()]);
    }

    pub fn mark_execution_succeeded(&mut self) {
        self.last_error = None;
        self.pause_reason = None;
        if let Some(started_at) = self.execution_started_at_ms {
            self.last_execution_duration_ms = Some(now_ms().saturating_sub(started_at));
        }
        self.execution_started_at_ms = None;
    }

    pub fn mark_paused(&mut self, reason: String) {
        self.pause_reason = Some(reason.clone());
        if let Some(started_at) = self.execution_started_at_ms {
            self.last_execution_duration_ms = Some(now_ms().saturating_sub(started_at));
        }
        self.execution_started_at_ms = None;
        self.set_status(TaskStatus::Paused);
        self.add_localized_log("暂停原因: %s", vec![reason.into()]);
    }

    pub fn running_duration_ms(&self, now_ms: u64) -> Option<u64> {
        if self.status != TaskStatus::Running {
            return None;
        }
        let started_at = self.execution_started_at_ms.unwrap_or(self.last_active_at_ms);
        Some(now_ms.saturating_sub(started_at))
    }

    pub fn display_execution_duration_ms(&self, now_ms: u64) -> Option<u64> {
        self.running_duration_ms(now_ms).or(self.last_execution_duration_ms)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TaskIndex {
    pub tasks: HashMap<String, String>,
    pub order_by_status: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub last_task_date: Option<String>,
    #[serde(default)]
    pub last_task_seq: u32,
}

impl TaskIndex {
    pub fn new() -> Self {
        let mut order_by_status = HashMap::new();
        for status in TaskStatus::all() {
            order_by_status.insert(status.to_string_key().to_string(), Vec::new());
        }
        Self { tasks: HashMap::new(), order_by_status, last_task_date: None, last_task_seq: 0 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskBoardSettings {
    pub max_concurrent: u32,
    pub default_priority: u32,
    pub auto_promote_delay_seconds: u64,
    #[serde(default = "default_task_board_auto_refresh")]
    pub auto_refresh: bool,
    #[serde(default = "default_task_board_refresh_interval_seconds")]
    pub refresh_interval_seconds: u64,
    #[serde(default = "default_scheduler_tick_interval_seconds")]
    pub scheduler_tick_interval_seconds: u64,
    #[serde(default = "default_auto_promote_tick_interval_seconds")]
    pub auto_promote_tick_interval_seconds: u64,
    #[serde(default = "default_failed_retry_minutes")]
    pub failed_retry_minutes: u32,
    #[serde(default = "default_failed_retry_max_attempts")]
    pub failed_retry_max_attempts: u32,
    #[serde(default = "default_running_timeout_minutes")]
    pub running_timeout_minutes: u32,
    #[serde(default = "default_pr_submitted_stall_timeout_seconds")]
    pub pr_submitted_stall_timeout_seconds: u32,
    #[serde(default = "default_task_workflow_id")]
    pub workflow_id: String,
    #[serde(skip)]
    pub workflow_snapshot: Option<crate::workflow::TaskPoolWorkflowSnapshotDto>,
}

impl TaskBoardSettings {
    pub fn apply_workflow_snapshot(
        &mut self,
        snapshot: Option<crate::workflow::TaskPoolWorkflowSnapshotDto>,
    ) {
        self.workflow_id =
            snapshot.as_ref().map_or_else(default_task_workflow_id, |workflow| workflow.id.clone());
        self.workflow_snapshot = snapshot;
    }

    pub fn workflow(&self) -> Option<crate::workflow::TaskWorkflow> {
        match &self.workflow_snapshot {
            Some(snapshot) => crate::workflow::task_workflow_from_snapshot(snapshot),
            None if self.workflow_id == crate::workflow::DEFAULT_TASK_WORKFLOW_ID => {
                Some(crate::workflow::default_task_workflow().into())
            }
            None => crate::workflow::task_workflow_by_id(&self.workflow_id),
        }
    }

    pub fn new() -> Self {
        Self {
            max_concurrent: 3,
            default_priority: 999,
            auto_promote_delay_seconds: 30,
            auto_refresh: default_task_board_auto_refresh(),
            refresh_interval_seconds: default_task_board_refresh_interval_seconds(),
            scheduler_tick_interval_seconds: default_scheduler_tick_interval_seconds(),
            auto_promote_tick_interval_seconds: default_auto_promote_tick_interval_seconds(),
            failed_retry_minutes: default_failed_retry_minutes(),
            failed_retry_max_attempts: default_failed_retry_max_attempts(),
            running_timeout_minutes: default_running_timeout_minutes(),
            pr_submitted_stall_timeout_seconds: default_pr_submitted_stall_timeout_seconds(),
            workflow_id: default_task_workflow_id(),
            workflow_snapshot: None,
        }
    }

    pub fn sanitized(mut self) -> Self {
        self.max_concurrent = self.max_concurrent.clamp(1, 10);
        self.refresh_interval_seconds = self.refresh_interval_seconds.clamp(1, 3600);
        self.scheduler_tick_interval_seconds = self.scheduler_tick_interval_seconds.clamp(1, 60);
        self.auto_promote_tick_interval_seconds =
            self.auto_promote_tick_interval_seconds.clamp(1, 3600);
        self.failed_retry_minutes = self.failed_retry_minutes.clamp(1, 1440);
        self.failed_retry_max_attempts = self.failed_retry_max_attempts.clamp(0, 10);
        self.running_timeout_minutes = self.running_timeout_minutes.clamp(1, 1440);
        self.pr_submitted_stall_timeout_seconds =
            self.pr_submitted_stall_timeout_seconds.clamp(5, 3600);
        if self.workflow_snapshot.is_none()
            && crate::workflow::task_workflow_by_id(&self.workflow_id).is_none()
        {
            self.workflow_id = default_task_workflow_id();
        }
        self
    }
}

impl Default for TaskBoardSettings {
    fn default() -> Self {
        Self::new()
    }
}

const fn default_task_board_auto_refresh() -> bool {
    true
}

const fn default_task_board_refresh_interval_seconds() -> u64 {
    60
}

const fn default_scheduler_tick_interval_seconds() -> u64 {
    1
}

const fn default_auto_promote_tick_interval_seconds() -> u64 {
    30
}

const fn default_failed_retry_minutes() -> u32 {
    20
}

const fn default_failed_retry_max_attempts() -> u32 {
    3
}

const fn default_running_timeout_minutes() -> u32 {
    20
}

const fn default_pr_submitted_stall_timeout_seconds() -> u32 {
    30
}

fn default_task_workflow_id() -> String {
    crate::workflow::DEFAULT_TASK_WORKFLOW_ID.to_string()
}

#[derive(Debug, Clone)]
pub struct TaskDraft {
    /// Missing keeps the selection, explicit null resets to the backend default.
    pub acp_native_selection: Option<Option<AcpNativeSelection>>,
    pub task_type: TaskType,
    pub label_ids: Option<Vec<String>>,
    pub module_ids: Option<Vec<String>>,
    pub affected_version_ids: Option<Vec<String>>,
    pub release_ids: Option<Vec<String>>,
    pub property_changes: vw_api_agent_scheduler::AgentSchedulerTaskPropertyChanges,
    pub priority: String,
    pub assignee: String,
    pub description: String,
    pub prompt: String,
    pub auto_promote_delay_seconds: String,
}

impl TaskDraft {
    pub fn version_ids(&self, field: TaskVersionField) -> Option<&[String]> {
        match field {
            TaskVersionField::Affected => self.affected_version_ids.as_deref(),
            TaskVersionField::Release => self.release_ids.as_deref(),
        }
    }

    pub fn version_ids_mut(&mut self, field: TaskVersionField) -> &mut Option<Vec<String>> {
        match field {
            TaskVersionField::Affected => &mut self.affected_version_ids,
            TaskVersionField::Release => &mut self.release_ids,
        }
    }
}

impl Default for TaskDraft {
    fn default() -> Self {
        Self {
            task_type: TaskType::default(),
            label_ids: None,
            module_ids: None,
            affected_version_ids: None,
            release_ids: None,
            property_changes: Default::default(),
            acp_native_selection: None,
            priority: "999".to_string(),
            assignee: "VibeWindow".to_string(),
            description: String::new(),
            prompt: String::new(),
            auto_promote_delay_seconds: "0".to_string(),
        }
    }
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod models_tests;
