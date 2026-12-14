#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcpDiagnosticStatus {
    Running,
    Connected,
    AuthenticationRequired,
    StartupFailed,
    HandshakeFailed,
    TimedOut,
    Cancelled,
    Unavailable,
}

impl AcpDiagnosticStatus {
    pub fn description(self) -> &'static str {
        match self {
            Self::Running => "正在网关启动进程并验证 ACP 握手…",
            Self::Connected => "启动成功 · 握手成功",
            Self::AuthenticationRequired => "启动成功 · 握手成功 · 需要认证（未自动认证）",
            Self::StartupFailed => "进程启动失败，请检查网关主机上的命令与环境",
            Self::HandshakeFailed => "启动成功 · ACP 握手失败",
            Self::TimedOut => "启动成功 · ACP 握手超时",
            Self::Cancelled => "诊断已取消",
            Self::Unavailable => "网关诊断不可用或不支持，请检查网关版本与连接",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AcpInstallFilter {
    #[default]
    All,
    Installed,
    NotInstalled,
}

#[derive(Debug, Clone)]
pub struct AcpSettingsState {
    pub(crate) python: crate::acp_python::State,
    pub install_filter: AcpInstallFilter,
    pub catalog_query: String,
    pub selected_agent: Option<String>,
    pub installed: std::collections::BTreeMap<String, bool>,
    pub installing_agent: Option<String>,
    pub install_id: Option<String>,
    pub(crate) cancelling_install: bool,
    pub(crate) install_progress: Option<gateway_desktop_settings::AcpInstallProgress>,
    pub(crate) native_model_help_expanded: std::collections::BTreeSet<String>,
    pub install_expanded: std::collections::BTreeSet<String>,
    pub(crate) checking_upstream: std::collections::BTreeSet<String>,
    pub install_instructions: std::collections::BTreeMap<
        String,
        Option<Result<gateway_desktop_settings::AcpInstallInstructions, String>>,
    >,
    pub install_reports: std::collections::BTreeMap<String, gateway_desktop_settings::AcpInstallReport>,
    pub(crate) copied_install_reports: std::collections::BTreeMap<String, std::time::Instant>,
    pub diagnostic_id: Option<String>,
    pub diagnostic_status: Option<AcpDiagnosticStatus>,
    pub diagnostic_agent: Option<String>,
    pub diagnostic_results: std::collections::BTreeMap<String, AcpDiagnosticStatus>,
    pub catalog: std::collections::BTreeMap<String, config_aggregate::AcpAgentConfig>,
    pub defaults:
        std::collections::BTreeMap<String, config_aggregate::AcpAgentConfig>,
    pub enabled: std::collections::BTreeSet<String>,
    pub icons: std::collections::BTreeMap<String, String>,
    pub editing_agent: Option<String>,
    pub(crate) editor_icon: Option<String>,
    pub(crate) icon_picker: bool,
    pub editor_args: Vec<String>,
    pub editor_env: Vec<(String, String)>,
    pub new_agent_expanded: bool,
    pub new_agent_name_input: String,
    pub new_agent_command_input: String,
    pub new_agent_args_input: String,
    pub loading: bool,
    pub(crate) catalog_generation: u64,
    pub(crate) install_status_generation: u64,
    pub(crate) install_status_loading: bool,
    pub adding_agent: bool,
    pub saving_agent: Option<String>,
    pub copied_agent: Option<String>,
    pub save_error: Option<String>,
    pub status_message: Option<String>,
    pub status_translation: Option<desktop_i18n::format::Message>,
    pub error_translation: Option<desktop_i18n::format::Message>,
}

impl AcpSettingsState {
    pub fn focus_agent(&mut self, key: String) {
        self.install_filter = AcpInstallFilter::All;
        self.catalog_query.clear();
        self.selected_agent = Some(key);
    }

    pub(crate) fn visible_agent<'a>(&self, agents: &'a [String]) -> Option<&'a String> {
        agents.iter().find(|key| Some(*key) == self.selected_agent.as_ref()).or_else(|| agents.first())
    }

    pub fn installation(&self, key: &str) -> Option<bool> {
        if key == crate::acp::EMPLOYEE_ACP_BACKEND {
            Some(true)
        } else {
            self.installed.get(key).copied()
        }
    }

    pub fn checking_installation(&self) -> bool {
        self.loading || self.install_status_loading
    }

    pub fn show_catalog_loading(&self) -> bool {
        self.loading && self.catalog.is_empty() && !self.new_agent_expanded
    }

    pub fn gateway_changed(&mut self) {
        let python_generation = self.python.generation.wrapping_add(1);
        *self = Self {
            catalog_generation: self.catalog_generation.wrapping_add(1),
            install_status_generation: self.install_status_generation.wrapping_add(1),
            ..Self::default()
        };
        self.python.generation = python_generation;
    }

    pub(crate) fn install_supported(&self, agent: &str) -> bool {
        self.install_instructions
            .get(agent)
            .and_then(Option::as_ref)
            .and_then(|result| result.as_ref().ok())
            .is_some_and(|info| info.supported)
    }
}

impl Default for AcpSettingsState {
    fn default() -> Self {
        Self {
            python: Default::default(),
            install_filter: AcpInstallFilter::All,
            catalog_query: String::new(),
            selected_agent: None,
            installed: Default::default(),
            installing_agent: None,
            install_id: None,
            cancelling_install: false,
            install_progress: None,
            native_model_help_expanded: Default::default(),
            install_expanded: Default::default(),
            checking_upstream: Default::default(),
            install_instructions: Default::default(),
            install_reports: Default::default(),
            copied_install_reports: Default::default(),
            diagnostic_id: None,
            diagnostic_status: None,
            diagnostic_agent: None,
            diagnostic_results: std::collections::BTreeMap::new(),
            catalog: std::collections::BTreeMap::new(),
            defaults: std::collections::BTreeMap::new(),
            enabled: std::collections::BTreeSet::new(),
            icons: Default::default(),
            editing_agent: None,
            editor_icon: None,
            icon_picker: false,
            editor_args: Vec::new(),
            editor_env: Vec::new(),
            new_agent_expanded: false,
            new_agent_name_input: String::new(),
            new_agent_command_input: String::new(),
            new_agent_args_input: String::new(),
            loading: false,
            catalog_generation: 0,
            install_status_generation: 0,
            install_status_loading: false,
            adding_agent: false,
            saving_agent: None,
            copied_agent: None,
            save_error: None,
            status_message: None,
            status_translation: None,
            error_translation: None,
        }
    }
}
