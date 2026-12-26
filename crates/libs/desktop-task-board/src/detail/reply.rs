use super::{CommentDelivery, CommentDraft, CommentTarget, State};
use crate::creation::{AiAgent, AiDirectory};
use desktop_chat_input::input_panel::execution_model_picker as models;
use desktop_chat_input::input_panel::panel::{AgentPicker, AgentPickerAction};
use serde::{Deserialize, Serialize};
use vw_api_acp_model::acp_model_source::AcpSessionModelSelection;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskReplyDelivery as Delivery, AgentSchedulerTaskReplyMode as Mode,
    AgentSchedulerTaskReplyOptions as Options, AgentSchedulerTaskReplySession as Session,
    AgentSchedulerTaskReplyTarget as SessionTarget,
};
use vw_api_transport::id::{TenantScope, UserId};

pub type PreferenceScope = (String, TenantScope, UserId);

#[derive(Debug, Clone)]
pub enum StreamUpdate {
    Started { cursor: u64, message_id: String },
    Delta { cursor: u64, text: String },
    Step(u64),
    Closed { terminal: bool },
}

#[derive(Default)]
pub struct CommentStream {
    pub session_id: String,
    pub account_generation: u64,
    pub request: u64,
    pub connection: Option<iced::task::Handle>,
    pub message_id: Option<String>,
    pub cursor: Option<u64>,
    pub buffer: String,
    pub preview: String,
    pub terminal: bool,
}

#[derive(Default)]
pub struct ReplyPreferences {
    pub comment_only: bool,
    pub agent: Option<String>,
    pub model: Option<ReplyModelPreference>,
}

#[derive(Deserialize, Serialize)]
pub struct ReplyModelPreference {
    pub agent: String,
    pub selection: AcpSessionModelSelection,
}

impl ReplyPreferences {
    pub fn model_for(&self, agent: Option<&str>) -> Option<AcpSessionModelSelection> {
        self.model
            .as_ref()
            .filter(|model| agent == Some(model.agent.as_str()))
            .map(|model| model.selection.clone())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReferenceKind {
    #[default]
    Tool,
    Skill,
    Mcp,
}

impl ReferenceKind {
    pub const ALL: [Self; 3] = [Self::Tool, Self::Skill, Self::Mcp];

    pub fn label(self) -> &'static str {
        match self {
            Self::Tool => "工具",
            Self::Skill => "技能",
            Self::Mcp => "MCP 工具",
        }
    }

    pub fn ids(self, options: &Options) -> Option<&[String]> {
        match self {
            Self::Tool => &options.tool_ids,
            Self::Skill => &options.skill_ids,
            Self::Mcp => &options.mcp_tool_ids,
        }
        .as_deref()
    }

    pub fn ids_mut(self, options: &mut Options) -> &mut Option<Vec<String>> {
        match self {
            Self::Tool => &mut options.tool_ids,
            Self::Skill => &mut options.skill_ids,
            Self::Mcp => &mut options.mcp_tool_ids,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Reference {
    pub id: String,
    pub label: String,
    pub description: String,
    pub kind: ReferenceKind,
}

impl Reference {
    pub fn label(&self, i18n: desktop_i18n::I18n) -> String {
        if self.kind == ReferenceKind::Tool {
            desktop_chat_tools::state::localized_tool_name(i18n, &self.id)
        } else {
            self.label.clone()
        }
    }

    pub fn matching<'a>(
        items: impl Iterator<Item = &'a Self>,
        i18n: desktop_i18n::I18n,
        kind: ReferenceKind,
        query: &str,
    ) -> Vec<(&'a Self, String)> {
        let mut visible = items
            .filter(|item| item.kind == kind)
            .filter_map(|item| {
                let label = item.label(i18n);
                desktop_chat_tools::tool_selector::matches_query(
                    query,
                    &[&label, &item.id, &item.description],
                )
                .then_some((item, label))
            })
            .collect::<Vec<_>>();
        if kind == ReferenceKind::Tool {
            visible.sort_by_key(|(item, _)| desktop_chat_tools::state::tool_group(&item.id));
        }
        visible
    }
}

#[derive(Debug, Clone)]
pub struct Directory {
    pub agents: Vec<AiAgent>,
    pub execution: Option<AiDirectory>,
    pub references: Vec<Reference>,
    pub unavailable: Vec<ReferenceKind>,
    pub session: Option<SessionTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferencePicker {
    Categories(Option<ReferenceKind>),
    Direct(ReferenceKind),
}

impl ReferencePicker {
    pub fn kind(self) -> Option<ReferenceKind> {
        match self {
            Self::Categories(kind) => kind,
            Self::Direct(kind) => Some(kind),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Action {
    Load,
    PickAgent(Option<String>),
    AgentPicker(AgentPickerAction),
    Model(models::Action),
    InheritModel,
    OpenReferences,
    OpenReferencePicker(ReferenceKind),
    CloseReferences,
    ReferenceKind(ReferenceKind),
    CloseReferenceKind,
    Search(String),
    Navigate(bool),
    SelectCurrent,
    ToggleReference(String),
    InheritReferences,
    ClearReferences,
    SessionLoaded { generation: u64, scope: PreferenceScope, result: Result<SessionTarget, String> },
    Loaded { generation: u64, scope: PreferenceScope, result: Result<Box<Directory>, String> },
}

#[derive(Default)]
pub struct ReplyDraft {
    pub agent: Option<String>,
    pub model: models::Picker,
    pub agent_picker: AgentPicker,
    pub resources: Options,
    pub request: Option<u64>,
    pub session_request: Option<u64>,
    pub scope: Option<PreferenceScope>,
    pub loaded_agent: Option<String>,
    pub directory: Option<Box<Directory>>,
    pub error: Option<String>,
    pub reference_picker: Option<ReferencePicker>,
    pub query: String,
    pub selected: usize,
}

impl ReplyDraft {
    pub fn loading_session(&self) -> bool {
        self.agent.is_some() && (self.request.is_some() || self.session_request.is_some())
    }

    pub fn close_popups(&mut self) {
        self.model.open = false;
        self.agent_picker.open = false;
        self.reference_picker = None;
    }

    pub fn can_pick_references(&self, agent: Option<&str>) -> bool {
        self.request.is_none()
            && agent.is_some()
            && self.loaded_agent.as_deref() == agent
            && self
                .directory
                .as_ref()
                .and_then(|directory| directory.execution.as_ref())
                .is_some_and(|execution| execution.acp_backend.is_none())
    }

    pub fn visible_references(
        &self,
        i18n: desktop_i18n::I18n,
        kind: ReferenceKind,
    ) -> Vec<(&Reference, String)> {
        Reference::matching(
            self.directory.iter().flat_map(|directory| &directory.references),
            i18n,
            kind,
            &self.query,
        )
    }

    pub fn options(&self) -> Options {
        let mut options = self.resources.clone();
        if let Some(model) = &self.model.model {
            if self
                .directory
                .as_ref()
                .and_then(|d| d.execution.as_ref())
                .is_some_and(|d| d.acp_backend.is_some())
            {
                options.acp_model_source = Some(model.source);
            }
            options.model.clone_from(&model.model);
        }
        options.reasoning_effort = self.model.reasoning_effort;
        options
    }

    fn settings_valid(&self, agent: &str) -> bool {
        if self.agent.is_none()
            && self.model.model.is_none()
            && self.options() == Options::default()
        {
            return true;
        }
        self.request.is_none()
            && self.loaded_agent.as_deref() == Some(agent)
            && self.directory.as_ref().is_some_and(|directory| {
                directory.execution.as_ref().is_some_and(|execution| {
                    (self.model.model.is_none() && self.model.reasoning_effort.is_none())
                        || self.model.can_submit(execution.model_context())
                }) && ReferenceKind::ALL.into_iter().all(|kind| {
                    kind.ids(&self.resources).is_none_or(|ids| {
                        !directory.unavailable.contains(&kind)
                            && ids.iter().all(|id| {
                                directory
                                    .references
                                    .iter()
                                    .any(|item| item.kind == kind && &item.id == id)
                            })
                    })
                })
            })
    }
}

impl State {
    pub fn reply_agent<'a>(&'a self, draft: &'a CommentDraft) -> Option<&'a str> {
        draft.reply.agent.as_deref().or_else(|| self.data.as_ref()?.reply_agent.as_deref())
    }

    pub fn reply_session<'a>(&'a self, draft: &'a CommentDraft) -> (Session, Option<&'a str>) {
        if let Some(agent) = &draft.reply.agent {
            if draft.reply.loading_session() {
                return (Session::Unavailable, None);
            }
            return draft
                .reply
                .directory
                .as_ref()
                .and_then(|directory| directory.session.as_ref())
                .filter(|target| target.agent.as_ref() == Some(agent))
                .map_or((Session::Unavailable, None), |target| {
                    (target.session, target.active_turn_id.as_deref())
                });
        }
        self.data.as_ref().map_or((Session::Unavailable, None), |data| {
            (data.reply_session, data.reply_active_turn_id.as_deref())
        })
    }

    pub fn reply_mode_allowed(&self, draft: &CommentDraft, mode: Mode) -> bool {
        if self.reply_agent(draft).is_none() {
            return false;
        }
        let (session, turn) = self.reply_session(draft);
        match mode {
            Mode::Start => matches!(session, Session::Missing | Session::Idle),
            Mode::Queue => session == Session::Busy,
            Mode::Restart => session == Session::Busy && turn.is_some(),
        }
    }

    pub fn reply_mode(&self, draft: &CommentDraft) -> Option<Mode> {
        match &draft.delivery {
            CommentDelivery::Automatic | CommentDelivery::Agent => [Mode::Start, Mode::Queue]
                .into_iter()
                .find(|&mode| self.reply_mode_allowed(draft, mode)),
            CommentDelivery::CommentOnly => None,
            CommentDelivery::Restart(_) => Some(Mode::Restart),
        }
    }

    pub fn reply_selection_current(&self, draft: &CommentDraft) -> bool {
        match &draft.delivery {
            CommentDelivery::CommentOnly => true,
            CommentDelivery::Restart(id) => {
                self.reply_mode_allowed(draft, Mode::Restart)
                    && self.reply_session(draft).1 == Some(id.as_str())
            }
            CommentDelivery::Automatic | CommentDelivery::Agent => {
                !(draft.delivery == CommentDelivery::Agent
                    || draft.reply.agent.is_some()
                    || draft.reply.options() != Options::default())
                    || self.reply_mode(draft).is_some()
            }
        }
    }

    pub fn is_comment_only(&self, draft: &CommentDraft) -> bool {
        self.reply_selection_current(draft) && self.reply_mode(draft).is_none()
    }

    pub fn reply_settings_valid(&self, draft: &CommentDraft) -> bool {
        draft.delivery == CommentDelivery::CommentOnly
            || self.reply_agent(draft).is_none_or(|agent| draft.reply.settings_valid(agent))
    }

    pub fn comment_delivery(&self, draft: &CommentDraft) -> Option<Delivery> {
        let agent = self.reply_agent(draft)?;
        let mode = self.reply_mode(draft)?;
        let options = draft.reply.options();
        Some(Delivery {
            session_id: None,
            agent: agent.to_owned(),
            mode,
            execution: (draft.reply.agent.is_some() || options != Options::default())
                .then_some(options),
            active_turn_id: match &draft.delivery {
                CommentDelivery::Restart(id) => Some(id.clone()),
                _ => None,
            },
        })
    }

    pub fn close_reply_popups(&mut self) {
        self.reply_menu_target = None;
        for draft in self.comment_drafts.values_mut() {
            draft.reply.close_popups();
        }
    }
}

pub fn picker_id(target: &CommentTarget) -> String {
    match target {
        CommentTarget::Task => "task-note-model".into(),
        CommentTarget::Reply(id) => format!("task-reply-model-{id}"),
    }
}
