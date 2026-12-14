const MAX_TASK_DETAIL_RENDER_CHARS: usize = 18_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundTaskKind {
    Shell,
    Agent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundTaskStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanonicalTaskStatus {
    Draft,
    Queued,
    Assigned,
    Dispatched,
    Acknowledged,
    Active,
    Running,
    Submitted,
    Revision,
    Blocked,
    Paused,
    Completed,
    Failed,
    Cancelled,
    Archived,
}

impl CanonicalTaskStatus {
    pub fn allows(self, action: TaskControlAction) -> bool {
        match action {
            TaskControlAction::Start => matches!(self, Self::Draft | Self::Queued),
            TaskControlAction::Retry => self == Self::Failed,
            TaskControlAction::Pause => matches!(
                self,
                Self::Assigned
                    | Self::Dispatched
                    | Self::Acknowledged
                    | Self::Active
                    | Self::Running
            ),
            TaskControlAction::Resume => self == Self::Paused,
            TaskControlAction::Cancel => matches!(
                self,
                Self::Draft
                    | Self::Queued
                    | Self::Assigned
                    | Self::Dispatched
                    | Self::Acknowledged
                    | Self::Active
                    | Self::Running
                    | Self::Submitted
                    | Self::Blocked
                    | Self::Paused
            ),
            TaskControlAction::Archive => {
                matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskControlAction {
    Start,
    Retry,
    Pause,
    Resume,
    Cancel,
    Archive,
}

impl TaskControlAction {
    pub fn command_name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Retry => "retry",
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Cancel => "cancel",
            Self::Archive => "archive",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Start => "启动",
            Self::Retry => "重试",
            Self::Pause => "暂停",
            Self::Resume => "恢复",
            Self::Cancel => "取消",
            Self::Archive => "归档",
        }
    }

    pub fn destructive(self) -> bool {
        matches!(self, Self::Cancel | Self::Archive)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundTask {
    pub id: String,
    pub session_id: String,
    pub kind: BackgroundTaskKind,
    pub title: String,
    pub status: BackgroundTaskStatus,
    pub canonical_status: CanonicalTaskStatus,
    pub detail: String,
    pub log: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BackgroundTaskPanel {
    pub tasks: Vec<BackgroundTask>,
    pub selected: usize,
    pub error: Option<String>,
    pub loading: bool,
}

impl BackgroundTaskPanel {
    pub fn replace(&mut self, tasks: Vec<BackgroundTask>) {
        let selected_id = self.tasks.get(self.selected).map(|task| task.id.clone());
        self.tasks = tasks;
        self.selected = selected_id
            .and_then(|id| self.tasks.iter().position(|task| task.id == id))
            .unwrap_or_default();
        self.error = None;
        self.loading = false;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskGraphNodeSummary {
    pub status: String,
    pub readiness: String,
    pub waiting_task_ids: Vec<String>,
    pub blocking_task_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskLogSummary {
    pub seq_no: i64,
    pub timestamp_ms: i64,
    pub transition: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskArtifactSummary {
    pub run_id: Option<String>,
    pub kind: String,
    pub name: String,
    pub path: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDetailView {
    pub task_id: String,
    pub graph: Result<TaskGraphNodeSummary, String>,
    pub logs: Result<Vec<TaskLogSummary>, String>,
    pub artifacts: Result<Vec<TaskArtifactSummary>, String>,
}

impl TaskDetailView {
    pub fn render_text(&self) -> String {
        let graph = match &self.graph {
            Ok(node) => format!(
                "任务图：\n  状态：{}\n  就绪性：{}\n  等待：{}\n  阻塞：{}",
                display(&node.status),
                display(&node.readiness),
                display_list(&node.waiting_task_ids),
                display_list(&node.blocking_task_ids),
            ),
            Err(error) => format!("任务图：加载失败：{}", display(error)),
        };
        let logs = match &self.logs {
            Ok(logs) if logs.is_empty() => "日志：暂无日志".to_string(),
            Ok(logs) => format!(
                "日志（受限）：\n{}",
                logs.iter()
                    .map(|log| format!(
                        "  #{} · {} · {}\n    {}",
                        log.seq_no,
                        log.timestamp_ms,
                        display(&log.transition),
                        display(&log.message),
                    ))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
            Err(error) => format!("日志：加载失败：{}", display(error)),
        };
        let artifacts = match &self.artifacts {
            Ok(artifacts) if artifacts.is_empty() => "产物：暂无产物".to_string(),
            Ok(artifacts) => format!(
                "产物（仅元数据）：\n{}",
                artifacts
                    .iter()
                    .map(|artifact| format!(
                        "  {} · {} · run {} · {}\n    路径（仅元数据）：{}",
                        display(&artifact.kind),
                        display(&artifact.name),
                        artifact.run_id.as_deref().map(display).unwrap_or("—"),
                        artifact.created_at_ms,
                        artifact.path.as_deref().map(display).unwrap_or("—"),
                    ))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
            Err(error) => format!("产物：加载失败：{}", display(error)),
        };
        let rendered = format!(
            "Scheduler 任务详情\n任务 ID：{}\n{}\n{}\n{}",
            display(&self.task_id),
            graph,
            logs,
            artifacts,
        );
        if rendered.chars().count() <= MAX_TASK_DETAIL_RENDER_CHARS {
            rendered
        } else {
            format!(
                "{}...",
                rendered
                    .chars()
                    .take(MAX_TASK_DETAIL_RENDER_CHARS.saturating_sub(3))
                    .collect::<String>()
            )
        }
    }
}

fn display(value: &str) -> &str {
    if value.is_empty() { "—" } else { value }
}

fn display_list(values: &[String]) -> String {
    if values.is_empty() { "—".to_string() } else { values.join(", ") }
}
