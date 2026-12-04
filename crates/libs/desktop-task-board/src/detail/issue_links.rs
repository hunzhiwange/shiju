use desktop_task_model::Task;
use iced::widget::text_editor;
use std::fmt;
use vw_api_agent_scheduler::AgentSchedulerTaskIssueLink;
use vw_api_transport::ProjectId;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Task,
    Web,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ProjectFilter {
    #[default]
    Current,
    All,
    Other(String),
}

impl fmt::Display for ProjectFilter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Current => "当前项目",
            Self::All => "全部项目",
            Self::Other(path) => path,
        })
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Open,
    Close,
    Switch(Kind),
    SelectProject(ProjectFilter),
    ProjectTasksLoaded { request: u64, result: Result<Vec<ProjectTasks>, String> },
    Search(String),
    Pick(TaskTarget),
    Url(String),
    Title(String),
    Note(text_editor::Action),
    Add,
    Remove(AgentSchedulerTaskIssueLink),
    OpenWeb(String),
    OpenProjectTask { project_id: ProjectId, task_id: String },
    ProjectTaskResolved { request: u64, task_id: String, result: Result<String, String> },
}

#[derive(Debug, Clone)]
pub struct ProjectTasks {
    pub project_id: ProjectId,
    pub directory: String,
    pub name: Option<String>,
    pub tasks: Option<Vec<Task>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskTarget {
    pub project_id: Option<ProjectId>,
    pub task_id: String,
}

#[derive(Default)]
pub struct Draft {
    pub kind: Kind,
    pub search: String,
    pub project: ProjectFilter,
    pub project_request: u64,
    pub project_tasks: Option<Result<Vec<ProjectTasks>, String>>,
    pub target: Option<TaskTarget>,
    pub url: String,
    pub title: String,
    pub note: text_editor::Content,
}

impl Draft {
    pub fn can_add(&self) -> bool {
        match self.kind {
            Kind::Task => self.target.is_some(),
            Kind::Web => !self.url.trim().is_empty() && !self.title.trim().is_empty(),
        }
    }

    pub fn link(&self) -> Option<AgentSchedulerTaskIssueLink> {
        if !self.can_add() {
            return None;
        }
        match self.kind {
            Kind::Task => self.target.as_ref().map(|target| AgentSchedulerTaskIssueLink::Task {
                task_id: target.task_id.clone(),
                project_id: target.project_id.clone(),
            }),
            Kind::Web => Some(AgentSchedulerTaskIssueLink::Web {
                url: self.url.clone(),
                title: self.title.clone(),
                note: self.note.text(),
            }),
        }
    }
}
