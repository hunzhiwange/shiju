use super::{
    DirectorySwitchBootstrap, GatewayUiRuntime, Path, Result, TerminalMode, TuiState, V3GatewayApp,
    anyhow, load_integrations_blocking, load_orchestration_blocking,
    load_session_capabilities_blocking, next_stream_request_id, run_event_loop, run_terminal,
};

pub fn run_tui(runtime: GatewayUiRuntime, model_name: &str) -> Result<()> {
    runtime.ensure_local_gateway_ready_blocking().map_err(|error| anyhow!(error))?;

    let mut state = initial_tui_state(&runtime);
    let loaded = load_session_capabilities_blocking(&runtime);
    let selected_model = if loaded.matrix.models.iter().any(|model| model == model_name) {
        Some(model_name.to_owned())
    } else {
        loaded.default_model
    };
    state.session_capabilities = loaded.matrix;
    state.settings_warnings = loaded.warnings;
    state.session_options.model.clone_from(&selected_model);
    state.status.model_name = selected_model;
    let integrations = load_integrations_blocking(&runtime);
    state.integration_catalog = integrations.items;
    state.integration_warnings = integrations.warnings;
    state.orchestration = load_orchestration_blocking(&runtime);
    let app = V3GatewayApp::new_with_terminal_mode(runtime, state, TerminalMode::Alternate);
    let terminal_mode = app.terminal_mode();

    run_terminal(terminal_mode, || run_event_loop(app)).map_err(Into::into)
}

pub(crate) fn initial_tui_state(runtime: &GatewayUiRuntime) -> TuiState {
    let mut state = TuiState::default();
    state.session.scope = runtime.scope().map(ToOwned::to_owned);
    state.project.workspace_root = Some(runtime.directory().to_path_buf());
    state
}

pub(super) fn load_resumed_state(
    runtime: &GatewayUiRuntime,
    session_id: &str,
) -> Result<TuiState, String> {
    let (loaded, fork_execution_started) = runtime.session_ui_resume_blocking(session_id)?;
    resumed_state(runtime, loaded, fork_execution_started)
}

pub(super) fn resumed_state(
    runtime: &GatewayUiRuntime,
    loaded: gateway_session::SessionUiLoadResult,
    fork_execution_started: Option<bool>,
) -> Result<TuiState, String> {
    use cli_gateway_transport::gateway::block_on_gateway;
    use cli_interaction_model::session_mode::AcpSessionMode;

    let mut state = TuiState::from_chat_session(&loaded.session);
    state.session.fork_execution_started = fork_execution_started;
    let default_model = state.status.model_name.clone();
    state.session_options.model.clone_from(&default_model);
    if let Some(binding) = loaded.agent_binding {
        let options = &mut state.session_options;
        options.delegate_agent = (binding.agent != "main").then_some(binding.agent);
        options.acp_backend = binding.acp_agent;
        if options.acp_backend.is_some() {
            let client =
                gateway_session::GatewaySessionClient::new(runtime.client().transport().clone());
            let directory = runtime.directory_value();
            let acp = block_on_gateway(
                client.acp_session_options(&loaded.session.id, directory.as_deref()),
            )?;
            options.acp_model_source = acp.acp_model_source;
            options.sync_acp_options(&acp);
            if options.uses_native()
                && acp.connected
                && fork_execution_started != Some(false)
                && let Ok(vw_api_acp_model::native_options::AcpNativeResponse::Catalog(catalog)) =
                    block_on_gateway(
                        client.acp_native_options(&loaded.session.id, directory.as_deref()),
                    )
            {
                options.restore_native(catalog);
            }
            if let Some(selection) = acp.selected_model {
                options.model = selection.model.map(|model| match selection.provider_id {
                    Some(provider) if !model.starts_with(&format!("{provider}/")) => {
                        format!("{provider}/{model}")
                    }
                    _ => model,
                });
            } else if fork_execution_started == Some(false) {
                options.model = default_model.clone();
            }
            if fork_execution_started == Some(false) {
                options.acp_session_mode = AcpSessionMode::ForceNew;
            }
        }
    }
    if fork_execution_started == Some(false) && state.session_options.acp_backend.is_none() {
        state.session_options.model = default_model.clone();
    }
    state.status.model_name.clone_from(&state.session_options.model);
    Ok(state)
}

pub(crate) fn restore_or_create_session_state(
    runtime: &mut GatewayUiRuntime,
) -> Result<TuiState, String> {
    let Some(session_id) = runtime.session_id() else {
        return Ok(initial_tui_state(runtime));
    };
    let scope = runtime.scope().map(ToOwned::to_owned);
    let mut state = load_resumed_state(runtime, session_id)?;
    state.session.scope = scope;
    state.project.workspace_root = Some(runtime.directory().to_path_buf());
    let title = (!state.session.title.trim().is_empty()).then(|| state.session.title.clone());
    runtime.bind_session_seed(state.session.session_id.clone(), state.session.scope.clone(), title);
    Ok(state)
}

pub(crate) fn bootstrap_directory_switch(
    mut runtime: GatewayUiRuntime,
    requested_path: &Path,
) -> Result<DirectorySwitchBootstrap, String> {
    let requested_path = if requested_path.is_absolute() {
        requested_path.to_path_buf()
    } else {
        runtime.directory().join(requested_path)
    };
    let project = runtime.resolve_project_directory_blocking(requested_path.as_path(), false)?;
    runtime.rebind_validated_directory(Path::new(project.directory.as_str()))?;

    let mut state = initial_tui_state(&runtime);
    let capabilities = load_session_capabilities_blocking(&runtime);
    if !capabilities.warnings.is_empty() {
        return Err(format!(
            "target capability bootstrap failed: {}",
            capabilities.warnings.join("; ")
        ));
    }
    state.status.model_name = capabilities.default_model;
    state.session_options.model.clone_from(&state.status.model_name);
    state.session_capabilities = capabilities.matrix;
    state.settings_warnings = capabilities.warnings;

    let integrations = load_integrations_blocking(&runtime);
    if !integrations.warnings.is_empty() {
        return Err(format!(
            "target integration bootstrap failed: {}",
            integrations.warnings.join("; ")
        ));
    }
    state.integration_catalog = integrations.items;
    state.integration_warnings = integrations.warnings;

    let orchestration = load_orchestration_blocking(&runtime);
    if !orchestration.warnings.is_empty() {
        return Err(format!(
            "target orchestration bootstrap failed: {}",
            orchestration.warnings.join("; ")
        ));
    }
    state.orchestration = orchestration;
    Ok(DirectorySwitchBootstrap::new(runtime, state))
}

pub(super) fn new_draft_id() -> String {
    use ordered_id::{Prefix, descending};

    descending(Prefix::Session, None)
        .unwrap_or_else(|_| format!("ses_{}", next_stream_request_id()))
}
