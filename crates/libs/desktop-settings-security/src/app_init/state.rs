#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutonomyListKind {
    AllowedCommands,
    ForbiddenPaths,
    ShellEnvPassthrough,
    AutoApprove,
    AlwaysAsk,
    AllowedRoots,
}

impl AutonomyListKind {
    pub const fn index(self) -> usize {
        match self {
            Self::AllowedCommands => 0,
            Self::ForbiddenPaths => 1,
            Self::ShellEnvPassthrough => 2,
            Self::AutoApprove => 3,
            Self::AlwaysAsk => 4,
            Self::AllowedRoots => 5,
        }
    }

    pub const fn has_suggestions(self) -> bool {
        matches!(self, Self::AllowedCommands)
    }
}

#[derive(Debug, Clone, Default)]
pub struct AutonomyListEditorState {
    drafts: [String; 6],
    errors: [Option<&'static str>; 6],
    pending_remove: Option<(AutonomyListKind, usize)>,
    pub suggestions_open: Option<AutonomyListKind>,
}

impl AutonomyListEditorState {
    pub fn draft(&self, kind: AutonomyListKind) -> &str {
        &self.drafts[kind.index()]
    }

    pub fn set_draft(&mut self, kind: AutonomyListKind, value: String) {
        self.drafts[kind.index()] = value;
        self.set_error(kind, None);
    }

    pub fn error(&self, kind: AutonomyListKind) -> Option<&'static str> {
        self.errors[kind.index()]
    }

    pub fn set_error(&mut self, kind: AutonomyListKind, error: Option<&'static str>) {
        self.errors[kind.index()] = error;
    }

    pub fn request_remove(&mut self, kind: AutonomyListKind, index: usize) {
        self.pending_remove = Some((kind, index));
    }

    pub fn is_remove_pending(&self, kind: AutonomyListKind, index: usize) -> bool {
        self.pending_remove == Some((kind, index))
    }

    pub fn pending_remove_index(&self, kind: AutonomyListKind) -> Option<usize> {
        self.pending_remove
            .and_then(|(pending_kind, index)| (pending_kind == kind).then_some(index))
    }

    pub fn cancel_remove(&mut self) {
        self.pending_remove = None;
    }
}

#[derive(Debug, Clone)]
pub struct AutonomySettingsState {
    pub active_tab: AutonomySettingsTab,
    pub tool_query: String,
    pub level: config_security::AutonomyLevel,
    pub workspace_only: bool,
    pub allowed_commands: Vec<String>,
    pub forbidden_paths: Vec<String>,
    pub require_approval_for_medium_risk: bool,
    pub block_high_risk_commands: bool,
    pub shell_redirect_policy: config_security::ShellRedirectPolicy,
    pub shell_env_passthrough: Vec<String>,
    pub auto_approve: Vec<String>,
    pub always_ask: Vec<String>,
    pub allowed_roots: Vec<String>,
    pub list_editor: AutonomyListEditorState,
    pub show_help_modal: bool,
    pub save_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutonomySettingsTab {
    Permissions,

}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolApproval {
    Default,
    AutoApprove,
    AlwaysAsk,
}

impl Default for AutonomySettingsState {
    fn default() -> Self {
        Self::from_config(&config_security::AutonomyConfig::default())
    }
}

impl AutonomySettingsState {
    pub fn from_config(config: &config_security::AutonomyConfig) -> Self {
        Self {
            active_tab: AutonomySettingsTab::Permissions,
            tool_query: String::new(),
            level: config.level,
            workspace_only: config.workspace_only,
            allowed_commands: config.allowed_commands.clone(),
            forbidden_paths: config.forbidden_paths.clone(),
            require_approval_for_medium_risk: config.require_approval_for_medium_risk,
            block_high_risk_commands: config.block_high_risk_commands,
            shell_redirect_policy: config.shell_redirect_policy,
            shell_env_passthrough: config.shell_env_passthrough.clone(),
            auto_approve: config.auto_approve.clone(),
            always_ask: config.always_ask.clone(),
            allowed_roots: config.allowed_roots.clone(),
            list_editor: AutonomyListEditorState::default(),
            show_help_modal: false,
            save_error: None,
        }
    }

    pub fn tool_approval(&self, name: &str) -> ToolApproval {
        if self.always_ask.iter().any(|tool| tool == name) {
            ToolApproval::AlwaysAsk
        } else if self.auto_approve.iter().any(|tool| tool == name) {
            ToolApproval::AutoApprove
        } else {
            ToolApproval::Default
        }
    }

    pub fn list(&self, kind: AutonomyListKind) -> &[String] {
        match kind {
            AutonomyListKind::AllowedCommands => &self.allowed_commands,
            AutonomyListKind::ForbiddenPaths => &self.forbidden_paths,
            AutonomyListKind::ShellEnvPassthrough => &self.shell_env_passthrough,
            AutonomyListKind::AutoApprove => &self.auto_approve,
            AutonomyListKind::AlwaysAsk => &self.always_ask,
            AutonomyListKind::AllowedRoots => &self.allowed_roots,
        }
    }

    pub fn list_mut(&mut self, kind: AutonomyListKind) -> &mut Vec<String> {
        match kind {
            AutonomyListKind::AllowedCommands => &mut self.allowed_commands,
            AutonomyListKind::ForbiddenPaths => &mut self.forbidden_paths,
            AutonomyListKind::ShellEnvPassthrough => &mut self.shell_env_passthrough,
            AutonomyListKind::AutoApprove => &mut self.auto_approve,
            AutonomyListKind::AlwaysAsk => &mut self.always_ask,
            AutonomyListKind::AllowedRoots => &mut self.allowed_roots,
        }
    }
}
