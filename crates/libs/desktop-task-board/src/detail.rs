use iced::widget::text_editor;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskAgentTurnStatus, AgentSchedulerTaskDetailDto, AgentSchedulerTaskReplyMode,
    AgentSchedulerTaskReplySession,
};

pub const COMMENT_EDITOR_ID: &str = "task-detail-comment";
pub const ATTACHMENT_INPUT_ID: &str = "task-detail-attachment";
pub const PROPERTY_INPUT_ID: &str = "task-detail-property";
pub const SIDEBAR_PREFS_KEY: &str = "task_detail_sidebar";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarSection {
    QuickActions,
    PullRequests,
    Execution,
    Details,
}

impl SidebarSection {
    pub const ALL: [Self; 4] =
        [Self::QuickActions, Self::PullRequests, Self::Execution, Self::Details];

    pub fn label(self) -> &'static str {
        match self {
            Self::QuickActions => "快捷操作",
            Self::PullRequests => "Pull Request",
            Self::Execution => "执行日志",
            Self::Details => "详情",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SidebarPreferences {
    order: Vec<SidebarSection>,
    hidden: Vec<SidebarSection>,
}

impl SidebarPreferences {
    pub fn sections(&self) -> Vec<SidebarSection> {
        let mut sections = Vec::with_capacity(SidebarSection::ALL.len());
        for section in self.order.iter().copied().chain(SidebarSection::ALL) {
            if !sections.contains(&section) {
                sections.push(section);
            }
        }
        sections
    }

    pub fn visible(&self, section: SidebarSection) -> bool {
        !self.hidden.contains(&section)
    }

    pub fn set_visible(&mut self, section: SidebarSection, visible: bool) {
        match (self.visible(section), visible) {
            (true, false) => self.hidden.push(section),
            (false, true) => self.hidden.retain(|hidden| *hidden != section),
            _ => {}
        }
    }

    pub fn move_to(&mut self, section: SidebarSection, target: SidebarSection) {
        if section == target {
            return;
        }
        let mut sections = self.sections();
        let Some(from) = sections.iter().position(|entry| *entry == section) else { return };
        let Some(to) = sections.iter().position(|entry| *entry == target) else { return };
        sections.remove(from);
        sections.insert(to, section);
        self.order = if sections == SidebarSection::ALL { Vec::new() } else { sections };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Status,
    Assignee,
    Priority,
    StartDate,
    DueDate,
    PullRequest,
    Properties,
    Custom,
    PropertyDefinition,
    LabelDefinition,
    Sidebar,
    Labels,
    Attachment,
}

#[derive(Debug, Clone)]
pub enum Event {
    Reload,
    PollReplies(u64),
    ExpandComment,
    CollapseComment,
    EditComment(text_editor::Action),
    ReplyTo(Option<String>),
    PostComment,
    StopReply(String),
    ToggleReplyMenu,
    CloseReplyMenu,
    SelectReplyMode(Option<AgentSchedulerTaskReplyMode>),
    AddAttachment,
    RemoveAttachment(usize),
    EditField(Option<Field>),
    EditProperty(String),
    CreateProperty(vw_api_agent_scheduler::AgentSchedulerTaskPropertyKind),
    CreateLabel,
    LabelCreated { task_id: String, label_id: String },
    SetLabel { id: String, selected: bool },
    ClearLabels,
    PickProperty {
        field_id: String,
        value: Option<vw_api_agent_scheduler::AgentSchedulerTaskPropertyValue>,
    },
    EditPropertyText(text_editor::Action),
    SubmitPropertyInput(String),
    AppendPropertyItem(String),
    FieldInput(String),
    PickField(Field, String),
    PickStatus(desktop_task_model::TaskStatus),
    ShiftCalendar(i32),
    DragSidebarSection(SidebarSection),
    DropSidebarSection(SidebarSection),
    MoveSidebarSection(SidebarSection, SidebarSection),
    SetSidebarSectionVisible(SidebarSection, bool),
    CancelSidebarDrag,
    ResetSidebar,
    SaveField,
    ClearField,
    UnlinkPullRequest(String),
    ToggleProperties,
    ToggleQuickActions,
    ToggleDetails,
    ToggleActivity,
    ShowExecution,
    ToggleRun(String),
    Loaded { request: u64, result: Result<AgentSchedulerTaskDetailDto, String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertySubmission {
    Selection,
    Input,
    ListItem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Load,
    PollReplies,
    PostComment,
    StopReply,
    SaveField,
    Unlink,
}

#[derive(Default)]
pub struct State {
    pub project: String,
    pub task_id: String,
    pub data: Option<AgentSchedulerTaskDetailDto>,
    pub request: Option<(u64, Operation)>,
    pub load_failed: bool,
    pub reply_poll_generation: u64,
    pub comment_expanded: bool,
    pub comment: text_editor::Content,
    pub comment_id: Option<String>,
    pub reply_to: Option<String>,
    pub attachments: Vec<String>,
    pub reply_menu_open: bool,
    pub reply_mode: Option<AgentSchedulerTaskReplyMode>,
    pub restart_turn_id: Option<String>,
    pub editor: Option<Field>,
    pub property_id: Option<String>,
    pub calendar_month: Option<chrono::NaiveDate>,
    pub property_text: text_editor::Content,
    pub sidebar_drag: Option<SidebarSection>,
    pub input: String,
    pub properties_collapsed: bool,
    pub quick_actions_collapsed: bool,
    pub details_collapsed: bool,
    pub activity_expanded: bool,
    pub expanded_run: Option<String>,
}

impl State {
    pub fn reply_mode_allowed(&self, mode: AgentSchedulerTaskReplyMode) -> bool {
        let Some(detail) = self.data.as_ref().filter(|detail| detail.reply_agent.is_some()) else {
            return false;
        };
        match mode {
            AgentSchedulerTaskReplyMode::Start => matches!(
                detail.reply_session,
                AgentSchedulerTaskReplySession::Missing | AgentSchedulerTaskReplySession::Idle
            ),
            AgentSchedulerTaskReplyMode::Queue => {
                detail.reply_session == AgentSchedulerTaskReplySession::Busy
            }
            AgentSchedulerTaskReplyMode::Restart => detail.reply_active_turn_id.is_some(),
        }
    }

    pub fn has_active_replies(&self) -> bool {
        self.data.as_ref().is_some_and(|detail| {
            detail.collaboration.comments.iter().any(|comment| {
                comment.agent_turn.as_ref().is_some_and(|turn| {
                    matches!(
                        turn.status,
                        AgentSchedulerTaskAgentTurnStatus::Queued
                            | AgentSchedulerTaskAgentTurnStatus::Running
                    )
                })
            })
        })
    }

    pub fn can_post(&self) -> bool {
        let body = self.comment.text();
        self.data.is_some()
            && !self.write_pending()
            && (!body.trim().is_empty() || !self.attachments.is_empty())
            && body.trim().chars().count() <= 4000
            && self.reply_selection_current()
    }

    pub fn reply_selection_current(&self) -> bool {
        self.reply_mode.is_none_or(|mode| self.reply_mode_allowed(mode))
            && (self.reply_mode != Some(AgentSchedulerTaskReplyMode::Restart)
                || self.data.as_ref().and_then(|detail| detail.reply_active_turn_id.as_ref())
                    == self.restart_turn_id.as_ref())
    }

    pub fn write_pending(&self) -> bool {
        self.request.is_some_and(|(_, operation)| operation != Operation::PollReplies)
    }
}
