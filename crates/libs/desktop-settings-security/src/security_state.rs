#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityListKind {
    DockerWorkspaceRoots,
}

impl SecurityListKind {
    pub const ALL: [Self; 1] = [
        Self::DockerWorkspaceRoots,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::DockerWorkspaceRoots => 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SecurityListEditorState {
    drafts: [String; 1],
    pending_remove: Option<(SecurityListKind, usize)>,
}

impl SecurityListEditorState {
    pub fn draft(&self, kind: SecurityListKind) -> &str {
        &self.drafts[kind.index()]
    }

    pub fn set_draft(&mut self, kind: SecurityListKind, value: String) {
        self.drafts[kind.index()] = value;
    }

    pub fn request_remove(&mut self, kind: SecurityListKind, index: usize) {
        self.pending_remove = Some((kind, index));
    }

    pub fn is_remove_pending(&self, kind: SecurityListKind, index: usize) -> bool {
        self.pending_remove == Some((kind, index))
    }

    pub fn pending_remove_index(&self, kind: SecurityListKind) -> Option<usize> {
        self.pending_remove
            .and_then(|(pending_kind, index)| (pending_kind == kind).then_some(index))
    }

    pub fn cancel_remove(&mut self) {
        self.pending_remove = None;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecuritySettingsTab {
    Bash,
    SandboxAndResources,
    Audit,
}

#[derive(Debug, Clone)]
pub struct SecuritySettingsState {
    pub active_tab: SecuritySettingsTab,
    pub policy_expanded: bool,
    pub validators_expanded: bool,
    pub bash: config_security::BashSecurityConfig,
    pub sandbox_enabled: bool,
    pub docker: config_security::DockerSandboxConfig,
    pub docker_memory_mb: String,
    pub docker_cpu_limit: String,
    pub resources_max_memory_mb: u32,
    pub resources_max_cpu_time_seconds: u64,
    pub resources_max_subprocesses: u32,
    pub resources_memory_monitoring: bool,
    pub audit_enabled: bool,
    pub audit_log_path: String,
    pub audit_max_size_mb: u32,
    pub audit_sign_events: bool,
    pub list_editor: SecurityListEditorState,
    pub show_help_modal: bool,
    pub save_error: Option<String>,
}

impl Default for SecuritySettingsState {
    fn default() -> Self {
        Self {
            active_tab: SecuritySettingsTab::Bash,
            policy_expanded: false,
            validators_expanded: false,
            bash: config_security::BashSecurityConfig::default(),
            sandbox_enabled: false,
            docker: Default::default(),
            docker_memory_mb: "512".into(),
            docker_cpu_limit: "1".into(),
            resources_max_memory_mb: 512,
            resources_max_cpu_time_seconds: 60,
            resources_max_subprocesses: 10,
            resources_memory_monitoring: true,
            audit_enabled: true,
            audit_log_path: "audit.log".to_string(),
            audit_max_size_mb: 100,
            audit_sign_events: false,
            list_editor: SecurityListEditorState::default(),
            show_help_modal: false,
            save_error: None,
        }
    }
}

impl SecuritySettingsState {
    pub fn list(&self, kind: SecurityListKind) -> &[String] {
        match kind {
            SecurityListKind::DockerWorkspaceRoots => &self.docker.allowed_workspace_roots,
        }
    }

    pub fn list_mut(&mut self, kind: SecurityListKind) -> &mut Vec<String> {
        match kind {
            SecurityListKind::DockerWorkspaceRoots => &mut self.docker.allowed_workspace_roots,
        }
    }
}
