use desktop_task_model::Task;
use iced::widget::text_editor;
use vw_api_agent_scheduler::AgentSchedulerTaskIssueLink;
use vw_api_transport::ProjectId;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Task,
    Web,
}

#[derive(Debug, Clone)]
pub enum Event {
    Open,
    Close,
    Switch(Kind),
    SelectProject(String),
    ProjectTasksLoaded { request: u64, result: Result<ProjectTasks, String> },
    Search(String),
    Pick(String),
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
    pub tasks: Vec<Task>,
}

#[derive(Default)]
pub struct Draft {
    pub kind: Kind,
    pub search: String,
    pub project_path: Option<String>,
    pub project_request: u64,
    pub project_tasks: Option<Result<ProjectTasks, String>>,
    pub task_id: Option<String>,
    pub url: String,
    pub title: String,
    pub note: text_editor::Content,
}

impl Draft {
    pub fn project_id(&self) -> Option<&ProjectId> {
        self.project_tasks.as_ref()?.as_ref().ok().map(|project| &project.project_id)
    }

    pub fn can_add(&self) -> bool {
        match self.kind {
            Kind::Task => {
                self.task_id.is_some()
                    && (self.project_path.is_none() || self.project_id().is_some())
            }
            Kind::Web => !self.url.trim().is_empty() && !self.title.trim().is_empty(),
        }
    }

    pub fn link(&self) -> Option<AgentSchedulerTaskIssueLink> {
        if !self.can_add() {
            return None;
        }
        match self.kind {
            Kind::Task => self.task_id.clone().map(|task_id| AgentSchedulerTaskIssueLink::Task {
                task_id,
                project_id: self.project_id().cloned(),
            }),
            Kind::Web => Some(AgentSchedulerTaskIssueLink::Web {
                url: self.url.clone(),
                title: self.title.clone(),
                note: self.note.text(),
            }),
        }
    }
}
