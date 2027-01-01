use vw_api_acp_model::acp_model_source::AcpModelSource;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ComposerScene {
    #[default]
    Office,
    Development,
    Design,
}

#[derive(Debug, Clone)]
pub enum WorkbenchTaskSchedulerPage {
    Modes,
    Agents { mode: WorkbenchTaskMode, catalog: WorkbenchTaskAgentCatalog },
    Native { agent: WorkbenchTaskAgent, state: super::super::native::Native, query: String },
    Managed(WorkbenchTaskAgent),
    Models { agent: WorkbenchTaskAgent, query: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkbenchTaskMode {
    Acp(AcpModelSource),
    Tui,
}

impl WorkbenchTaskMode {
    pub const CLIENT_ACP: Self = Self::Acp(AcpModelSource::SessionModel);
    pub const NATIVE_ACP: Self = Self::Acp(AcpModelSource::CliLocal);
    pub const ALL: [Self; 3] = [Self::CLIENT_ACP, Self::NATIVE_ACP, Self::Tui];

    pub fn for_runtime(runtime: &session_ui_types::WorkbenchRuntime) -> Self {
        use session_ui_types::WorkbenchRuntime;
        match runtime {
            WorkbenchRuntime::ClientAcp { .. } => Self::CLIENT_ACP,
            WorkbenchRuntime::NativeAcp { .. } => Self::NATIVE_ACP,
            WorkbenchRuntime::Tui => Self::Tui,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Acp(AcpModelSource::SessionModel) => "ACP · 客户端模型",
            Self::Acp(AcpModelSource::CliLocal) => "ACP · 智能体原生模型",
            Self::Tui => "TUI · 智能体原生模型",
        }
    }

    pub fn model_source(self) -> Option<AcpModelSource> {
        match self {
            Self::Acp(source) => Some(source),
            Self::Tui => None,
        }
    }
}

impl std::fmt::Display for WorkbenchTaskMode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.label())
    }
}

#[derive(Debug, Clone)]
pub struct WorkbenchTaskAgent {
    pub native_scope: Option<super::super::native::NativeScope>,
    pub key: String,
    pub label: String,
}

#[derive(Debug, Clone)]
pub enum WorkbenchNativeEvent {
    Open(String),
    Search(String),
    Change(super::super::native::NativeAction),
    Loaded(super::super::native::NativeReply),
    Confirm,
}

#[derive(Debug, Clone)]
pub enum WorkbenchTaskAgentCatalog {
    Loading(iced::widget::Id),
    Ready(Vec<WorkbenchTaskAgent>),
    Failed,
}

#[derive(Debug, Clone, Default)]
pub struct InputPopoverState {
    pub scene: ComposerScene,
    pub category: Option<usize>,
    pub category_menu_open: bool,
    pub recommended_prompt: bool,
    pub shortcut_search: Option<String>,
    pub quick_message_group: Option<config_ui::QuickMessageGroup>,
    pub employee_commands: bool,
    pub shiju_skill: bool,
    pub media_shortcuts: bool,
    pub workbench_task_scheduler: Option<WorkbenchTaskSchedulerPage>,
}

impl InputPopoverState {
    pub fn close_recommendation_menus(&mut self) {
        self.category_menu_open = false;
        self.recommended_prompt = false;
    }

    pub fn set_category_menu(&mut self, open: bool) {
        self.category_menu_open = open;
        if open {
            self.recommended_prompt = false;
            self.employee_commands = false;
            self.quick_message_group = None;
            self.shiju_skill = false;
            self.set_media_shortcuts(false);
        }
    }

    pub fn set_recommended_prompt(&mut self, open: bool) {
        self.recommended_prompt = open;
        if open {
            self.category_menu_open = false;
            self.employee_commands = false;
            self.quick_message_group = None;
            self.shiju_skill = false;
            self.set_media_shortcuts(false);
        }
    }

    pub fn set_quick_message_group(&mut self, group: Option<config_ui::QuickMessageGroup>) {
        if group.is_some() {
            self.employee_commands = false;
            self.close_recommendation_menus();
            self.shiju_skill = false;
            self.set_media_shortcuts(false);
        }
        self.shortcut_search = None;
        self.quick_message_group = group;
    }

    pub fn toggle_shiju_skill(&mut self) -> bool {
        self.shortcut_search = None;
        self.shiju_skill = !self.shiju_skill;
        if self.shiju_skill {
            self.employee_commands = false;
            self.quick_message_group = None;
            self.close_recommendation_menus();
            self.set_media_shortcuts(false);
        }
        self.shiju_skill
    }

    pub fn set_media_shortcuts(&mut self, open: bool) {
        self.shortcut_search = None;
        self.media_shortcuts = open;
        self.workbench_task_scheduler = None;
        if open {
            self.employee_commands = false;
            self.quick_message_group = None;
            self.close_recommendation_menus();
            self.shiju_skill = false;
        }
    }

    pub fn set_employee_commands(&mut self, open: bool) {
        self.employee_commands = open;
        if open {
            self.quick_message_group = None;
            self.close_recommendation_menus();
            self.shiju_skill = false;
            self.set_media_shortcuts(false);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionRequest {
    pub window: Option<iced::window::Id>,
    pub account: u64,
    pub navigation: u64,
    pub project: Option<String>,
    pub root: Option<String>,
    pub directory: String,
    pub session: Option<String>,
    pub sequence: u64,
}

#[derive(Debug, Clone)]
pub enum MentionCatalog {
    Loading,
    Ready(Vec<vw_api_session::CollaborationAgent>),
    Denied,
    Failed,
    MissingProject,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkbenchCandidate {
    pub key: String,
    pub label: String,
    pub target: session_ui_types::WorkbenchTarget,
}

impl WorkbenchCandidate {
    pub fn mode(&self) -> WorkbenchTaskMode {
        WorkbenchTaskMode::for_runtime(&self.target.runtime)
    }
}

#[derive(Debug, Clone)]
pub enum MentionTarget {
    Project(vw_api_session::CollaborationAgent),
    Workbench(WorkbenchCandidate),
}

impl MentionTarget {
    pub fn label(&self) -> &str {
        match self {
            Self::Project(agent) => &agent.display_name,
            Self::Workbench(candidate) => &candidate.label,
        }
    }
}

#[derive(Debug, Clone)]
pub enum MentionModelEvent {
    Back,
    Mode(usize),
    FixedModel,
    Confirm,
    Search(String),
    Client(Option<String>),
    Native(WorkbenchNativeEvent),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MentionChoice {
    Agent(String),
    #[cfg(not(target_arch = "wasm32"))]
    Workbench(usize),
    File(String),
    Skill(String),
    Retry,
}

#[derive(Debug, Clone)]
pub enum ReferenceTarget {
    File { path: String, cursor: Option<(usize, usize)> },
    Directory(String),
    SkillSnapshot { id: String, name: String, content: String },
}

#[derive(Debug, Clone)]
pub enum MentionEvent {
    OpenSkill(String),
    OpenFile(String),
    ReferenceResolved(MentionRequest, Result<ReferenceTarget, &'static str>),
    Loaded(MentionRequest, MentionCatalog),
    #[cfg(not(target_arch = "wasm32"))]
    WorkbenchLoaded(MentionRequest, Result<Vec<WorkbenchCandidate>, ()>),
    #[cfg(not(target_arch = "wasm32"))]
    Model(MentionRequest, u64, MentionModelEvent),
    Choose(MentionRequest, MentionChoice),
    Select(std::ops::Range<usize>),
    InlineCursor {
        cursor: iced::widget::text_editor::Cursor,
        delete: bool,
        next: Option<desktop_chat_tools::state::ManualContextItem>,
        selected: Vec<desktop_chat_tools::state::ManualContextItem>,
    },
    Undo,
    Redo,
}
