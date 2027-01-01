use session_ui_types::ChatMessage;
use vw_api_media::ImageEditTurn;
pub use vw_api_media::{MediaModelSelection, MediaOperation};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AcpHistoryReplayMode {
    Discard,
    Full,
    Summary,
    Recent,
}

impl AcpHistoryReplayMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Discard => "discard",
            Self::Full => "full",
            Self::Summary => "summary",
            Self::Recent => "recent",
        }
    }

    pub fn from_str(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "discard" => Self::Discard,
            "full" => Self::Full,
            "recent" => Self::Recent,
            "summary" => Self::Summary,
            _ => Self::Discard,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatSendBehavior {
    Queue,
    StopAndSend,
    Guide,
}

impl ChatSendBehavior {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queue => "queue",
            Self::StopAndSend => "stop_send",
            Self::Guide => "guide",
        }
    }

    pub fn from_str(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "stop_send" | "stop-and-send" | "stop_and_send" | "stop" => Self::StopAndSend,
            "guide" => Self::Guide,
            _ => Self::Queue,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Queue => "添加到队列",
            Self::StopAndSend => "停止并发送",
            Self::Guide => "通过消息引导",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Queue => "发送到队列，保持当前排队逻辑。",
            Self::StopAndSend => "立刻停止当前请求，并开始发送。",
            Self::Guide => "等待当前一轮工具完成，下一轮请求前。",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct CollaborationSend {
    pub draft: session_ui_types::CollaborationDraftSnapshot,
    pub mode: vw_api_session::CollaborationMode,
    pub attachments: Vec<String>,
    pub layout: Option<String>,
    pub tools: Vec<String>,
    pub skills: Vec<String>,
    pub shiju_skills: Vec<desktop_chat_tools::state::ShijuSkillSelection>,
    pub nonce: u64,
    pub new_parent: bool,
}

impl std::fmt::Debug for CollaborationSend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CollaborationSend").field("mode", &self.mode).finish_non_exhaustive()
    }
}

impl CollaborationSend {
    /// Plain @ mentions are queued as editable drafts and consumed by the main chat turn.
    pub fn uses_main_session(&self) -> bool {
        !self.draft.mentions.is_empty()
            && !super::input::slash_palette::collaboration_command(&self.draft.body)
    }

    pub fn intent(&self) -> vw_api_session::CollaborationIntent {
        vw_api_session::CollaborationIntent {
            body: self.draft.body.clone(),
            mode: self.mode,
            selection: (!self.draft.mentions.is_empty()).then(|| {
                vw_api_session::CollaborationSelection::Mentions(self.draft.mentions.clone())
            }),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AgentRequest {
    pub collaboration: Option<CollaborationSend>,
    pub knowledge: Option<desktop_chat_tools::state::KnowledgeSnapshot>,
    pub media_model: Option<MediaModelChoice>,
    pub id: u64,
    pub session: String,
    pub query: String,
    pub root: Option<String>,
    pub model: Option<String>,
    pub reasoning_effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
    pub acp_test: bool,
    pub acp_model_source: vw_api_acp_model::acp_model_source::AcpModelSource,
    pub acp_native_selection: Option<vw_api_acp_model::native_options::AcpNativeSelection>,
    pub acp_agent: Option<String>,
    pub acp_allowed_tools: Option<Vec<String>>,
    pub agent: Option<String>,
    pub allowed_tools: Option<Vec<String>>,
    pub require_agent_tool: bool,
    pub acp_force_new_session: bool,
    pub acp_history_mode: AcpHistoryReplayMode,
    pub acp_recent_count: usize,
    pub full_access_enabled: Option<bool>,
    pub resume_history_only: bool,
    pub workflow_mode_enabled: bool,
    pub goal_mode_enabled: bool,
    pub history: Vec<ChatMessage>,
}

impl std::hash::Hash for AgentRequest {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        use std::hash::Hash;
        self.id.hash(state);
        if let Some(send) = &self.collaboration {
            send.nonce.hash(state);
            send.draft.body.hash(state);
            for tag in &send.draft.mentions {
                (&tag.key, tag.start, tag.end).hash(state);
            }
        }
    }
}

impl PartialEq for AgentRequest {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.collaboration == other.collaboration
    }
}

impl Eq for AgentRequest {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaModelChoice {
    Selected(MediaModelSelection),
    AutomaticImageGeneration,
    AutomaticWorkflow(MediaOperation),
    AutomaticVideoUnderstanding,
    EditImage(ImageEditTurn),
}

impl MediaModelChoice {
    pub fn operation(&self) -> MediaOperation {
        match self {
            Self::Selected(selection) => selection.operation,
            Self::AutomaticImageGeneration => MediaOperation::ImageGenerate,
            Self::AutomaticWorkflow(operation) => *operation,
            Self::AutomaticVideoUnderstanding => MediaOperation::VideoUnderstand,
            Self::EditImage(_) => MediaOperation::ImageEdit,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PendingMediaModel {
    pub selection: MediaModelChoice,
    pub display_name: String,
    pub prompt: String,
}

impl PendingMediaModel {
    pub fn generation_prompt(&self, query: &str, has_attachments: bool) -> Option<String> {
        let operation = self.selection.operation();
        (matches!(operation, MediaOperation::ImageGenerate | MediaOperation::ImageEdit)
            || (operation == MediaOperation::VideoGenerate && !has_attachments))
        .then(|| query.replacen(&self.prompt, "", 1).trim().to_owned())
    }
}

#[derive(Debug, Clone)]
pub struct QueueItem {
    pub collaboration: Option<CollaborationSend>,
    pub knowledge: Option<desktop_chat_tools::state::KnowledgeSnapshot>,
    pub media_model: Option<PendingMediaModel>,
    pub created_ms: u64,
    pub query: String,
    pub attachments: Vec<String>,
    pub root: Option<String>,
    pub model: Option<String>,
    pub reasoning_effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
    pub acp_test: bool,
    pub acp_model_source: vw_api_acp_model::acp_model_source::AcpModelSource,
    pub acp_native_selection: Option<vw_api_acp_model::native_options::AcpNativeSelection>,
    pub acp_agent: Option<String>,
    pub acp_allowed_tools: Option<Vec<String>>,
    pub agent: Option<String>,
    pub allowed_tools: Option<Vec<String>>,
    pub require_agent_tool: bool,
    pub acp_force_new_session: bool,
    pub acp_history_mode: AcpHistoryReplayMode,
    pub acp_recent_count: usize,
    pub full_access_enabled: bool,
    pub send_behavior: ChatSendBehavior,
    pub request_history_override: Option<Vec<ChatMessage>>,
    pub resume_history_only: bool,
    pub workflow_mode_enabled: bool,
    pub goal_mode_enabled: bool,
}


pub fn reset_history_snapshots(
    active_request: &mut Option<std::sync::Arc<AgentRequest>>,
    queue: &mut [QueueItem],
    retained_chat: &[ChatMessage],
) {
    if active_request.as_ref().is_some_and(|r| r.collaboration.is_some()) {
        *active_request = None;
    } else if let Some(request) = active_request.as_mut() {
        std::sync::Arc::make_mut(request).history = retained_chat.to_vec();
    }
    for item in queue {
        if item.resume_history_only || item.request_history_override.is_some() {
            item.request_history_override = Some(retained_chat.to_vec());
        }
    }
}

pub enum QueueAction {
    Remove(usize),
    Edit(usize),
    Guide(usize),
    Up(usize),
    Down(usize),
    Copy(usize),
}

pub enum QueueEffect {
    None,
    Edit(QueueItem),
    Send(QueueItem),
    Copy(String),
}

pub fn update_queue(queue: &mut Vec<QueueItem>, action: QueueAction) -> QueueEffect {
    match action {
        QueueAction::Remove(i) => {
            if i < queue.len() { queue.remove(i); }
        }
        QueueAction::Edit(i) => {
            if i < queue.len() {
                let mut item = queue.remove(i);
                if item.collaboration.is_none()
                    && !item.media_model.as_ref().is_some_and(|pending| {
                        matches!(
                            pending.selection.operation(),
                            MediaOperation::ImageUnderstand
                                | MediaOperation::VideoUnderstand
                                | MediaOperation::AudioTranscribe
                        )
                    })
                {
                    item.attachments.clear();
                }
                return QueueEffect::Edit(item);
            }
        }
        QueueAction::Guide(i) => {
            if i < queue.len() {
                let mut item = queue.remove(i);
                item.send_behavior = ChatSendBehavior::StopAndSend;
                return QueueEffect::Send(item);
            }
        }
        QueueAction::Up(i) => {
            if i > 0 && i < queue.len() { queue.swap(i, i - 1); }
        }
        QueueAction::Down(i) => {
            if i + 1 < queue.len() { queue.swap(i, i + 1); }
        }
        QueueAction::Copy(i) => {
            if let Some(item) = queue.get(i)
                && !item.query.is_empty()
            { return QueueEffect::Copy(item.query.clone()); }
        }
    }
    QueueEffect::None
}

#[derive(Debug, Clone, Default)]
pub struct RequestLifecycle {
    pub pending_collaboration_stop: Option<u64>,
    pub collaboration_runs:
        std::collections::HashMap<u64, std::sync::Arc<vw_api_session::CollaborationSnapshot>>,
    pub queue: Vec<QueueItem>,
    pub active_agent_request: Option<std::sync::Arc<AgentRequest>>,
    pub guide_yield_requested: bool,
    pub is_requesting: bool,
    pub submit_anim: u8,
    pub request_started_ms: u64,
    pub processing_timer: runtime_time::ActiveTimer,
    pub llm_timer: runtime_time::ActiveTimer,
}

impl RequestLifecycle {
    pub fn begin_timing(&mut self, started_ms: u64, now: web_time::Instant) {
        self.is_requesting = true;
        self.guide_yield_requested = false;
        self.request_started_ms = started_ms;
        self.processing_timer.reset();
        self.processing_timer.start_at(now);
        self.llm_timer.reset();
        self.submit_anim = 0;
    }

    pub fn clear_request(&mut self) {
        self.pending_collaboration_stop = None;
        self.is_requesting = false;
        self.guide_yield_requested = false;
        self.submit_anim = 0;
        self.active_agent_request = None;
    }

    pub fn submit_tick(&mut self, is_requesting: bool) -> bool {
        if !is_requesting {
            self.submit_anim = 0;
            return false;
        }
        self.submit_anim = (self.submit_anim + 1) % 3;
        true
    }
}

impl QueueItem {
    pub fn into_request(
        self,
        id: u64,
        session: String,
        query: String,
        history: Vec<ChatMessage>,
        full_access_enabled: Option<bool>,
    ) -> AgentRequest {
        AgentRequest {
            collaboration: self.collaboration,
            knowledge: self.knowledge.map(|mut snapshot| {
                if snapshot.session == "__empty__" {
                    snapshot.session = session.clone();
                }
                snapshot
            }),
            media_model: self.media_model.map(|pending| pending.selection),
            id, session, query, history, full_access_enabled,
            root: self.root,
            model: self.model,
            reasoning_effort: self.reasoning_effort,
            acp_test: self.acp_test,
            acp_model_source: self.acp_model_source,
            acp_native_selection: self.acp_native_selection,
            acp_agent: self.acp_agent,
            acp_allowed_tools: self.acp_allowed_tools,
            agent: self.agent,
            allowed_tools: self.allowed_tools,
            require_agent_tool: self.require_agent_tool,
            acp_force_new_session: self.acp_force_new_session,
            acp_history_mode: self.acp_history_mode,
            acp_recent_count: self.acp_recent_count,
            resume_history_only: self.resume_history_only,
            workflow_mode_enabled: self.workflow_mode_enabled,
            goal_mode_enabled: self.goal_mode_enabled,
        }
    }
}

#[cfg(test)]
#[path = "request_tests.rs"]
mod request_tests;

pub enum DispatchKind {
    StopActive,
    Replace,
    Guide,
    Queue,
    Start,
}

impl RequestLifecycle {
    pub fn dispatch_kind(&self, behavior: ChatSendBehavior, can_stop_active: bool) -> DispatchKind {
        match behavior {
            ChatSendBehavior::StopAndSend if self.is_requesting && can_stop_active => DispatchKind::StopActive,
            ChatSendBehavior::StopAndSend => DispatchKind::Replace,
            ChatSendBehavior::Guide if self.is_requesting => DispatchKind::Guide,
            ChatSendBehavior::Queue if self.is_requesting => DispatchKind::Queue,
            ChatSendBehavior::Guide | ChatSendBehavior::Queue => DispatchKind::Start,
        }
    }
}
