use iced::widget::text_editor;
use vw_api_agent_scheduler::AgentSchedulerTaskIssueLink;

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
    Search(String),
    Pick(String),
    Url(String),
    Title(String),
    Note(text_editor::Action),
    Add,
    Remove(AgentSchedulerTaskIssueLink),
    OpenWeb(String),
}

#[derive(Default)]
pub struct Draft {
    pub kind: Kind,
    pub search: String,
    pub task_id: Option<String>,
    pub url: String,
    pub title: String,
    pub note: text_editor::Content,
}

impl Draft {
    pub fn can_add(&self) -> bool {
        match self.kind {
            Kind::Task => self.task_id.is_some(),
            Kind::Web => !self.url.trim().is_empty() && !self.title.trim().is_empty(),
        }
    }

    pub fn link(&self) -> Option<AgentSchedulerTaskIssueLink> {
        if !self.can_add() {
            return None;
        }
        match self.kind {
            Kind::Task => {
                self.task_id.clone().map(|task_id| AgentSchedulerTaskIssueLink::Task { task_id })
            }
            Kind::Web => Some(AgentSchedulerTaskIssueLink::Web {
                url: self.url.clone(),
                title: self.title.clone(),
                note: self.note.text(),
            }),
        }
    }
}
