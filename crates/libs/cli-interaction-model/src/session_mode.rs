use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_acp_model::acp_session::{AcpOptionKind, AcpSessionOption, AcpSessionOptions};
use vw_api_acp_model::native_options::*;

/// Compatibility path for managed SessionModel connections without native categories.
pub fn managed_reasoning_effort_option(options: &[AcpSessionOption]) -> Option<&AcpSessionOption> {
    options.iter().find(|option| {
        !option.choices.is_empty()
            && matches!(
                &option.kind,
                AcpOptionKind::Config { id }
                    if matches!(id.as_str(), "reasoning_effort" | "thought_level" | "effort")
            )
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReasoningEffort {
    #[default]
    Auto,
    None,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PermissionMode {
    #[default]
    Default,
    Plan,
    AcceptEdits,
    Bypass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelegateAgentOption {
    pub key: Option<String>,
    pub label: String,
}

impl DelegateAgentOption {
    pub fn main() -> Self {
        Self { key: None, label: "main".to_string() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpBackendOption {
    pub key: Option<String>,
    pub label: String,
}

impl AcpBackendOption {
    pub(crate) fn default_backend() -> Self {
        Self { key: None, label: "原生智能体".to_string() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SessionExecutionSnapshot {
    pub effort: ReasoningEffort,
    pub permission_mode: PermissionMode,
    pub delegate_agent: Option<String>,
    pub acp_backend: Option<String>,
    pub acp_model_source: AcpModelSource,
    pub acp_native_selection: Option<AcpNativeSelection>,
    pub acp_force_new_session: bool,
    pub full_access_enabled: bool,
    pub subagent_mode_enabled: bool,
    pub workflow_mode: WorkflowMode,
    pub goal_mode: GoalMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AcpSessionMode {
    #[default]
    Reuse,
    ForceNew,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AccessMode {
    #[default]
    Standard,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubagentMode {
    #[default]
    Disabled,
    Enabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkflowMode {
    #[default]
    Disabled,
    Enabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GoalMode {
    Disabled,
    #[default]
    Enabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCapabilityMatrix {
    pub models: Vec<String>,
    pub efforts: Vec<ReasoningEffort>,
    pub model_efforts: std::collections::HashMap<String, Vec<ReasoningEffort>>,
    pub supports_thinking: bool,
    pub supports_fast: bool,
    pub permission_modes: Vec<PermissionMode>,
    pub delegate_agents: Vec<DelegateAgentOption>,
    pub acp_backends: Vec<AcpBackendOption>,
    pub acp_backend_by_agent: std::collections::HashMap<String, String>,
    pub agent_descriptions: std::collections::HashMap<String, String>,
}

impl SessionCapabilityMatrix {
    pub fn visible_efforts(&self, model: Option<&str>) -> impl Iterator<Item = ReasoningEffort> + '_ {
        self.efforts_for_model(model).iter().copied().filter(|e| *e != ReasoningEffort::Auto)
    }

    pub fn efforts_for_model(&self, model: Option<&str>) -> &[ReasoningEffort] {
        model
            .and_then(|model| self.model_efforts.get(model))
            .map(Vec::as_slice)
            .unwrap_or(&self.efforts)
    }
}

impl Default for SessionCapabilityMatrix {
    fn default() -> Self {
        Self {
            models: Vec::new(),
            efforts: Vec::new(),
            model_efforts: std::collections::HashMap::new(),
            supports_thinking: false,
            supports_fast: false,
            permission_modes: vec![PermissionMode::Default],
            delegate_agents: vec![DelegateAgentOption::main()],
            acp_backends: vec![AcpBackendOption::default_backend()],
            acp_backend_by_agent: Default::default(),
            agent_descriptions: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SessionOptions {
    pub model: Option<String>,
    pub effort: ReasoningEffort,
    pub thinking: bool,
    pub fast: bool,
    pub permission_mode: PermissionMode,
    pub bypass_confirmed: bool,
    pub delegate_agent: Option<String>,
    pub acp_backend: Option<String>,
    pub acp_model_source: AcpModelSource,
    pub acp_session_mode: AcpSessionMode,
    pub acp_native_selection: Option<AcpNativeSelection>,
    pub native_catalog: Option<AcpNativeCatalog>,
    pub acp_options: Vec<AcpSessionOption>,
    pub access_mode: AccessMode,
    pub subagent_mode: SubagentMode,
    pub workflow_mode: WorkflowMode,
    pub goal_mode: GoalMode,
}

impl SessionOptions {
    pub fn execution_snapshot(&self) -> SessionExecutionSnapshot {
        SessionExecutionSnapshot {
            effort: self.effort,
            permission_mode: if self.permission_mode == PermissionMode::Bypass
                && !self.bypass_confirmed
            {
                PermissionMode::Default
            } else {
                self.permission_mode
            },
            delegate_agent: self.delegate_agent.clone(),
            acp_backend: self.acp_backend.clone(),
            acp_model_source: self.acp_model_source,
            acp_native_selection: self.acp_native_selection.clone(),
            acp_force_new_session: self.acp_session_mode == AcpSessionMode::ForceNew,
            full_access_enabled: self.full_access_enabled(),
            subagent_mode_enabled: self.subagent_mode == SubagentMode::Enabled,
            workflow_mode: self.workflow_mode,
            goal_mode: self.goal_mode,
        }
    }

    pub fn select_acp_backend(&mut self, backend: Option<String>) {
        if self.acp_backend == backend {
            return;
        }
        self.acp_session_mode =
            if backend.is_some() { AcpSessionMode::ForceNew } else { AcpSessionMode::Reuse };
        self.acp_backend = backend;
        self.acp_model_source = AcpModelSource::default();
        self.reset_acp_options();
    }

    pub fn reset_acp_options(&mut self) {
        self.acp_options.clear();
        self.native_catalog = None;
        self.acp_native_selection = None;
    }

    pub fn uses_native(&self) -> bool {
        self.acp_backend.is_some() && self.acp_model_source == AcpModelSource::CliLocal
    }

    pub fn restore_native(&mut self, catalog: AcpNativeCatalog) {
        if !self.uses_native() || self.acp_backend.as_ref() != Some(&catalog.backend) {
            return;
        }
        let values: Vec<_> = catalog
            .options
            .iter()
            .filter(|option| {
                option.read_only.is_none()
                    && matches!(
                        option.state,
                        AcpNativeState::Confirmed | AcpNativeState::Acknowledged | AcpNativeState::Scheduled
                    )
            })
            .filter_map(|option| {
                Some(AcpNativeEntry {
                    address: option.address.clone(),
                    value: option.current.clone()?,
                })
            })
            .collect();
        self.acp_native_selection = (!values.is_empty())
            .then(|| AcpNativeSelection { backend: catalog.backend.clone(), values });
        self.native_catalog = Some(catalog);
    }

    pub fn native_label(&self, category: &str) -> Option<&str> {
        let option = self
            .native_catalog
            .as_ref()?
            .options
            .iter()
            .find(|o| o.category.as_deref() == Some(category))?;
        if option.state == AcpNativeState::Invalidated {
            return Some("已失效，请重选");
        }
        match (&option.kind, option.current.as_ref()?) {
            (AcpNativeKind::Select(values), AcpNativeValue::Select(id)) => {
                Some(values.iter().find(|c| &c.id == id).map_or(id.as_str(), |c| c.name.as_str()))
            }
            (_, AcpNativeValue::Boolean(value)) => Some(if *value { "true" } else { "false" }),
            _ => None,
        }
    }

    pub fn native_summary(&self) -> String {
        if self.native_catalog.is_none() && self.acp_session_mode == AcpSessionMode::Reuse {
            return "智能体模型 · 待读取".into();
        }
        let options = self.native_catalog.iter().flat_map(|c| &c.options);
        let status = if options.clone().any(|o| o.state == AcpNativeState::Invalidated) {
            "已失效，请重选"
        } else if self.acp_native_selection.is_none() {
            "智能体默认"
        } else if options.clone().any(|o| o.state == AcpNativeState::Pending) {
            "待确认"
        } else if options.clone().any(|o| o.state == AcpNativeState::Acknowledged) {
            "已应答"
        } else {
            "已选择"
        };
        self.native_label("model")
            .map_or_else(|| status.into(), |model| format!("{model} · {status}"))
    }

    pub fn sync_acp_options(&mut self, options: &AcpSessionOptions) {
        self.acp_options.clone_from(&options.options);
    }

    pub fn acp_reasoning_label(&self) -> Option<&str> {
        if self.uses_native() {
            return self.native_label("thought_level").filter(|label| visible_effort_id(label));
        }
        let option = managed_reasoning_effort_option(&self.acp_options)?;
        if !visible_effort_id(&option.current) {
            return None;
        }
        option
            .choices
            .iter()
            .find(|choice| choice.id == option.current)
            .map(|choice| choice.name.as_str())
            .or_else(|| (!option.current.trim().is_empty()).then_some(option.current.as_str()))
    }

    pub fn acp_force_new_session(&self) -> bool {
        self.acp_session_mode == AcpSessionMode::ForceNew
    }

    pub fn full_access_enabled(&self) -> bool {
        self.access_mode == AccessMode::Full
    }

    pub fn explicit_full_access_enabled(&self) -> bool {
        self.access_mode == AccessMode::Full
    }

    pub fn set_permission_mode(&mut self, mode: PermissionMode, dangerous_confirmed: bool) {
        self.permission_mode = mode;
        self.bypass_confirmed = mode == PermissionMode::Bypass && dangerous_confirmed;
    }

    pub fn set_full_access(&mut self, enabled: bool) {
        let next = if enabled { AccessMode::Full } else { AccessMode::Standard };
        if self.access_mode == next {
            return;
        }
        self.access_mode = next;
        if self.acp_backend.is_some() {
            self.acp_session_mode = AcpSessionMode::ForceNew;
        }
    }

    pub fn subagent_mode_enabled(&self) -> bool {
        self.subagent_mode == SubagentMode::Enabled
    }

    pub fn set_subagent_mode(&mut self, enabled: bool) {
        self.subagent_mode = if enabled { SubagentMode::Enabled } else { SubagentMode::Disabled };
    }
}

pub fn visible_effort_id(id: &str) -> bool {
    !matches!(id.trim().to_ascii_lowercase().as_str(), "auto" | "default" | "默认" | "")
}
