use vw_api_acp_model::acp_model_source::AcpModelSource;

use super::session_mode::{GoalMode, PermissionMode, ReasoningEffort, WorkflowMode};
use super::vim::VimMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKey {
    Model,
    ModelSource,
    DelegateAgent,
    AcpBackend,
    AcpOptions,
    FullAccess,
    SubagentMode,
    WorkflowMode,
    GoalMode,
    Effort,
    Fast,
    Theme,
    OutputStyle,
    Permissions,
    Vim,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingRow {
    pub key: SettingKey,
    pub label: &'static str,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsValues {
    pub model: Option<String>,
    pub acp_model_source: AcpModelSource,
    pub delegate_agent: Option<String>,
    pub acp_backend: Option<String>,
    pub full_access_enabled: bool,
    pub subagent_mode_enabled: bool,
    pub workflow_mode: WorkflowMode,
    pub goal_mode: GoalMode,
    pub effort: ReasoningEffort,
    pub fast: bool,
    pub theme: String,
    pub permission_mode: PermissionMode,
    pub vim_mode: VimMode,
}

impl Default for SettingsValues {
    fn default() -> Self {
        Self {
            model: None,
            acp_model_source: AcpModelSource::default(),
            delegate_agent: None,
            acp_backend: None,
            full_access_enabled: false,
            subagent_mode_enabled: false,
            workflow_mode: WorkflowMode::Disabled,
            goal_mode: GoalMode::Enabled,
            effort: ReasoningEffort::Auto,
            fast: false,
            theme: "Dark".to_string(),
            permission_mode: PermissionMode::Default,
            vim_mode: VimMode::Disabled,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsModelPicker {
    pub selected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsDelegateAgentPicker {
    pub selected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsAcpBackendPicker {
    pub selected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsPanel {
    pub rows: Vec<SettingRow>,
    pub query: String,
    pub selected: usize,
    pub original: Box<SettingsValues>,
    pub pending: Box<SettingsValues>,
    pub model_options: Vec<String>,
    pub model_picker: Option<SettingsModelPicker>,
    pub delegate_agent_options: Vec<super::session_mode::DelegateAgentOption>,
    pub delegate_agent_picker: Option<SettingsDelegateAgentPicker>,
    pub acp_backend_options: Vec<super::session_mode::AcpBackendOption>,
    pub acp_backend_picker: Option<SettingsAcpBackendPicker>,
}

impl SettingsPanel {
    pub fn new(mut values: SettingsValues) -> Self {
        values.goal_mode = GoalMode::Enabled;
        Self {
            rows: vec![
                SettingRow { key: SettingKey::Model, label: "模型", unavailable_reason: None },
                SettingRow {
                    key: SettingKey::ModelSource,
                    label: "模型来源",
                    unavailable_reason: None,
                },
                SettingRow {
                    key: SettingKey::DelegateAgent,
                    label: "委托代理",
                    unavailable_reason: None,
                },
                SettingRow {
                    key: SettingKey::AcpBackend,
                    label: "ACP 后端",
                    unavailable_reason: None,
                },
                SettingRow {
                    key: SettingKey::AcpOptions,
                    label: "ACP 会话选项",
                    unavailable_reason: None,
                },
                SettingRow {
                    key: SettingKey::FullAccess,
                    label: "完全访问",
                    unavailable_reason: None,
                },
                SettingRow {
                    key: SettingKey::SubagentMode,
                    label: "子智能体模式",
                    unavailable_reason: None,
                },
                SettingRow {
                    key: SettingKey::WorkflowMode,
                    label: "工作流模式",
                    unavailable_reason: None,
                },
                SettingRow {
                    key: SettingKey::Effort, label: "推理强度", unavailable_reason: None
                },
                SettingRow {
                    key: SettingKey::Fast, label: "快速模式", unavailable_reason: None
                },
                SettingRow { key: SettingKey::Theme, label: "主题", unavailable_reason: None },
                SettingRow {
                    key: SettingKey::OutputStyle,
                    label: "输出样式",
                    unavailable_reason: Some("当前 Gateway 未提供输出样式持久化能力".to_string()),
                },
                SettingRow {
                    key: SettingKey::Permissions,
                    label: "权限模式",
                    unavailable_reason: None,
                },
                SettingRow { key: SettingKey::Vim, label: "Vim 模式", unavailable_reason: None },
            ],
            query: String::new(),
            selected: 0,
            original: Box::new(values.clone()),
            pending: Box::new(values),
            model_options: Vec::new(),
            model_picker: None,
            delegate_agent_options: Vec::new(),
            delegate_agent_picker: None,
            acp_backend_options: Vec::new(),
            acp_backend_picker: None,
        }
    }

    pub fn for_capabilities(
        values: SettingsValues,
        capabilities: &super::session_mode::SessionCapabilityMatrix,
    ) -> Self {
        let mut panel = Self::new(values);
        panel.model_options.clone_from(&capabilities.models);
        panel.delegate_agent_options.clone_from(&capabilities.delegate_agents);
        panel.acp_backend_options.clone_from(&capabilities.acp_backends);
        for row in &mut panel.rows {
            row.unavailable_reason = match row.key {
                SettingKey::Model
                    if panel.pending.acp_backend.is_none() && capabilities.models.is_empty() =>
                {
                    Some("当前没有发现可选模型".to_string())
                }
                SettingKey::DelegateAgent if capabilities.delegate_agents.len() <= 1 => {
                    Some("当前配置未声明可委托 Agent".to_string())
                }
                SettingKey::AcpBackend if capabilities.acp_backends.len() <= 1 => {
                    Some("当前没有发现已启用 ACP 后端".to_string())
                }
                SettingKey::ModelSource if panel.pending.acp_backend.is_none() => {
                    Some("仅在选中 ACP 智能体后可切换模型来源".to_string())
                }
                SettingKey::AcpOptions if panel.pending.acp_backend.is_none() => {
                    Some("仅在选中 ACP 智能体后可查看会话选项".to_string())
                }
                SettingKey::FullAccess
                    if !capabilities.permission_modes.contains(&PermissionMode::Bypass) =>
                {
                    Some("Gateway 安全配置未声明完整访问能力".to_string())
                }
                SettingKey::Effort
                    if panel.pending.acp_backend.is_none()
                        && capabilities.visible_efforts(panel.pending.model.as_deref()).next().is_none() =>
                {
                    Some("当前 provider 未声明推理强度能力".to_string())
                }
                SettingKey::Fast if !capabilities.supports_fast => {
                    Some("当前 Gateway stream 契约未提供快速模式".to_string())
                }
                SettingKey::OutputStyle => {
                    Some("当前 Gateway 未提供输出样式持久化能力".to_string())
                }
                SettingKey::Permissions if capabilities.permission_modes.is_empty() => {
                    Some("当前 Gateway 未声明可用权限模式".to_string())
                }
                _ => None,
            };
        }
        panel
    }

    pub fn open_model_picker(&mut self) -> bool {
        if self.model_options.is_empty() {
            return false;
        }
        let selected = self
            .pending
            .model
            .as_ref()
            .and_then(|model| self.model_options.iter().position(|candidate| candidate == model))
            .unwrap_or_default();
        self.model_picker = Some(SettingsModelPicker { selected });
        true
    }

    pub fn value_label(&self, key: SettingKey) -> String {
        match key {
            SettingKey::Model => self.pending.model.clone().unwrap_or_else(|| "自动".to_string()),
            SettingKey::ModelSource => match self.pending.acp_model_source {
                AcpModelSource::SessionModel => "客户端模型".to_string(),
                AcpModelSource::CliLocal => "智能体原生模型".to_string(),
            },
            SettingKey::DelegateAgent => self
                .delegate_agent_options
                .iter()
                .find(|agent| agent.key == self.pending.delegate_agent)
                .map(|agent| agent.label.clone())
                .unwrap_or_else(|| {
                    self.pending.delegate_agent.clone().unwrap_or_else(|| "main".to_string())
                }),
            SettingKey::AcpBackend => self
                .acp_backend_options
                .iter()
                .find(|backend| backend.key == self.pending.acp_backend)
                .map(|backend| backend.label.clone())
                .unwrap_or_else(|| {
                    self.pending.acp_backend.clone().unwrap_or_else(|| "默认 ACP".to_string())
                }),
            SettingKey::AcpOptions => "查看与调整".to_string(),
            SettingKey::FullAccess => {
                if self.pending.full_access_enabled { "已启用（危险）" } else { "关闭" }.to_string()
            }
            SettingKey::SubagentMode => {
                if self.pending.subagent_mode_enabled { "开" } else { "关" }.to_string()
            }
            SettingKey::WorkflowMode => {
                if self.pending.workflow_mode == WorkflowMode::Enabled { "开" } else { "关" }
                    .to_string()
            }
            SettingKey::GoalMode => {
                if self.pending.goal_mode == GoalMode::Enabled { "开" } else { "关" }.to_string()
            }
            SettingKey::Effort if self.pending.effort == ReasoningEffort::Auto => "—".into(),
            SettingKey::Effort => format!("{:?}", self.pending.effort).to_ascii_lowercase(),
            SettingKey::Fast => if self.pending.fast { "开" } else { "关" }.to_string(),
            SettingKey::Theme => self.pending.theme.clone(),
            SettingKey::OutputStyle => "默认".to_string(),
            SettingKey::Permissions => {
                format!("{:?}", self.pending.permission_mode).to_ascii_lowercase()
            }
            SettingKey::Vim => format!("{:?}", self.pending.vim_mode).to_ascii_lowercase(),
        }
    }

    pub fn cancel(&mut self) {
        self.pending = self.original.clone();
    }
}
