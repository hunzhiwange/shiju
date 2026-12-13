pub fn build_security_settings(
    full_agent_cfg: &config_aggregate::Config,
) -> crate::security_state::SecuritySettingsState {
    let security_cfg = &full_agent_cfg.security;

    crate::security_state::SecuritySettingsState {
        active_tab: crate::security_state::SecuritySettingsTab::Bash,
        policy_expanded: false,
        validators_expanded: false,
        bash: security_cfg.bash.clone(),
        docker: security_cfg.sandbox.docker.clone(),
        docker_memory_mb: security_cfg.sandbox.docker.memory_limit_mb.map(|n| n.to_string()).unwrap_or_default(),
        docker_cpu_limit: security_cfg.sandbox.docker.cpu_limit.map(|n| n.to_string()).unwrap_or_default(),
        sandbox_enabled: security_cfg.sandbox.enabled,
        resources_max_memory_mb: security_cfg.resources.max_memory_mb.clamp(32, 65_536),
        resources_max_cpu_time_seconds: security_cfg
            .resources
            .max_cpu_time_seconds
            .clamp(1, 86_400),
        resources_max_subprocesses: security_cfg.resources.max_subprocesses.clamp(1, 10_000),
        resources_memory_monitoring: security_cfg.resources.memory_monitoring,
        audit_enabled: security_cfg.audit.enabled,
        audit_log_path: {
            let value = security_cfg.audit.log_path.trim().to_string();
            if value.is_empty() { "audit.log".to_string() } else { value }
        },
        audit_max_size_mb: security_cfg.audit.max_size_mb.clamp(1, 10_000),
        audit_sign_events: security_cfg.audit.sign_events,
        list_editor: crate::security_state::SecurityListEditorState::default(),
        show_help_modal: false,
        save_error: None,
    }
}
