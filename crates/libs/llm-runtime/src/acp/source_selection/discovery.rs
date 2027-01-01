//! Explicit gateway operation. Source validation and capability reads never call this.
use super::{SelectionHost, validate_source_capability};
use crate::acp::{
    cache::DraftRequest,
    config::{acp_override_specs, normalize_acp_agent_config},
    host::{DraftAccess, DraftScope},
    native_models,
    native_options::{NativeAccess, project_native_catalog},
};
use acp_client::{AcpClient, DraftFailure};
use acp_types::SessionCapabilities;
use agent_client_protocol::{SessionConfigOption, SessionConfigOptionValue as Wire};
use std::{ops::ControlFlow, path::Path, time::Duration};
use vw_api_acp_model::native_options::{AcpNativeError as Failure, AcpNativeResponse as Response};
use vw_api_acp_model::{
    acp_model_source::AcpModelSource, acp_session::AcpSessionOptions, native_options::*,
};

/// The gateway resolves the requested profile to a backend and checks its launch allowlist
/// against the actual command. A profile name by itself never authorizes session/new.
pub async fn discover<H: SelectionHost>(
    scope: DraftScope<'_>,
    intent: Option<AcpNativeSelection>,
    authorize: impl FnOnce(&acp_types::AcpAgentConfig) -> Result<DraftAccess, Failure> + Send,
) -> Response {
    let result = tokio::time::timeout(Duration::from_secs(20), async {
        let directory = crate::acp::session::draft_workspace::<H>(scope.directory)?;
        let scope = DraftScope { directory: &directory, ..scope };
        let backend = scope.backend;
        if [scope.gateway, scope.identity, scope.form, scope.project, backend]
            .iter()
            .any(|s| s.trim().is_empty())
            || H::project_id().as_deref() != Some(scope.project)
            || acp_agent_registry::normalize_agent_name(backend)
                == acp_agent_registry::EMPLOYEE_ACP_BACKEND
        {
            return Err(Failure::ConnectionRequired);
        }
        if let Some(intent) = &intent {
            intent.validate()?;
            if intent.values.iter().any(|entry| {
                matches!(&entry.address, AcpNativeAddress::Config(id)
                    if acp_access_policy::session_mode_preference::is_private_config_key(id))
            }) {
                return Err(Failure::ReadOnly);
            }
            if intent.backend != backend {
                return Err(Failure::BackendMismatch);
            }
        }
        let tenant = H::tenant();
        let request = DraftRequest::begin(tenant.clone(), &scope);
        let work = async {
            let mut options = AcpSessionOptions::default();
            H::annotate_model_source(&mut options, backend);
            validate_source_capability(
                &options.model_source_capabilities,
                AcpModelSource::CliLocal,
            )
            .map_err(|_| Failure::SourceMismatch)?;
            let config = H::config().await.map_err(|_| Failure::Rejected)?;
            let spec = acp_agent_registry::resolve_agent_spec_with_overrides(
                backend,
                Some(&acp_override_specs(&config)),
            )
            .ok_or(Failure::BackendMismatch)?;
            let cfg = normalize_acp_agent_config(
                backend,
                &agent_config::schema::AcpAgentConfig {
                    command: spec.command,
                    args: spec.args,
                    env: spec.env,
                },
            );
            let mut cfg =
                acp_types::AcpAgentConfig { command: cfg.command, args: cfg.args, env: cfg.env };
            let presets = native_models::for_command(backend, &cfg);
            if presets.is_none() {
                resolve_command(&mut cfg, &directory)?;
            }
            AcpClient::ensure_desktop_native_access(backend, false)
                .map_err(|_| Failure::ConnectionRequired)?;
            let permission = authorize(&cfg)?;
            let _lease = H::worktree_lease(&directory).map_err(|_| Failure::MissingDirectory)?;
            if request.stop.is_cancelled()
                || tenant != H::tenant()
                || H::project_id().as_deref() != Some(scope.project)
            {
                return Err(Failure::Stale);
            }
            // No process (including npx) is needed to validate a bundled draft choice.
            if let Some(models) = presets {
                return native_models::preview(backend, models, intent.as_ref(), &cfg);
            }
            let access = if cfg.env.is_empty()
                && acp_agent_registry::agent_registry::built_in_agent_key(backend) == Some(backend)
                && acp_agent_registry::reviewed_agent_command(backend)
                    .ok()
                    .flatten()
                    .is_some_and(|(command, args)| command == cfg.command && args == cfg.args)
            {
                NativeAccess::VerifiedBuiltin
            } else {
                NativeAccess::Custom
            };
            let client = AcpClient::new(backend, cfg);
            let response =
                probe(client, &directory, Preview::new(backend, access, intent), permission).await;
            if request.stop.is_cancelled()
                || tenant != H::tenant()
                || H::project_id().as_deref() != Some(scope.project)
            {
                return Err(Failure::Stale);
            }
            Ok(response)
        };
        tokio::select! {
            biased;
            _ = request.stop.cancelled() => Err(Failure::Stale),
            response = work => response,
        }
    })
    .await;
    result.unwrap_or(Err(Failure::Timeout)).unwrap_or_else(Response::Failed)
}

fn resolve_command(cfg: &mut acp_types::AcpAgentConfig, cwd: &Path) -> Result<(), Failure> {
    let command = Path::new(cfg.command.trim());
    if command.as_os_str().is_empty() {
        return Err(Failure::NotInstalled);
    }
    if cfg.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
        || cfg.env.contains_key(acp_client::CONNECTION_RELAY_ENV)
        || cfg.command.starts_with("vw-session-model:")
    {
        return Err(Failure::ConnectionRequired);
    }
    let path =
        if command.components().count() > 1 { cwd.join(command) } else { command.to_path_buf() };
    let executable = shell_command::resolve_executable(path.to_str().ok_or(Failure::NotInstalled)?)
        .filter(|p| p.is_absolute())
        .ok_or(Failure::NotInstalled)?;
    let name =
        executable.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
    if matches!(
        name.as_str(),
        "npx" | "npm" | "pnpm" | "yarn" | "bunx" | "bun" | "uv" | "uvx" | "pipx" | "deno"
    ) {
        return Err(Failure::ConnectionRequired);
    }
    cfg.command = executable.into_os_string().into_string().map_err(|_| Failure::NotInstalled)?;
    Ok(())
}

async fn probe(
    client: AcpClient,
    cwd: &Path,
    preview: Preview,
    permission: DraftAccess,
) -> Response {
    let options = client.session_options_without_session().ok();
    probe_with_options(client, cwd, preview, permission, options).await
}

async fn probe_with_options(
    client: AcpClient,
    cwd: &Path,
    mut preview: Preview,
    permission: DraftAccess,
    options: Option<Vec<SessionConfigOption>>,
) -> Response {
    if let Some(options) = options
        && let Some(response) = preview.stateless(options, permission == DraftAccess::Preview)
    {
        return response;
    }
    if permission == DraftAccess::StatelessOnly {
        return Response::Failed(Failure::ConnectionRequired);
    }
    client
        .probe_draft(cwd.to_owned(), move |info| {
            preview
                .step(info, permission == DraftAccess::Preview)
                .unwrap_or_else(|err| ControlFlow::Break(Response::Failed(err)))
        })
        .await
        .unwrap_or_else(|err| {
            Response::Failed(match err {
                DraftFailure::NotInstalled => Failure::NotInstalled,
                DraftFailure::LoginRequired => Failure::LoginRequired,
                DraftFailure::ConnectionRequired => Failure::ConnectionRequired,
                DraftFailure::Timeout => Failure::Timeout,
                DraftFailure::Rejected => Failure::Rejected,
                DraftFailure::PreviewUnavailable => Failure::PreviewUnavailable,
            })
        })
}

struct Preview {
    backend: String,
    access: NativeAccess,
    entries: Vec<AcpNativeEntry>,
    applied: usize,
}

impl Preview {
    fn new(backend: &str, access: NativeAccess, intent: Option<AcpNativeSelection>) -> Self {
        Self {
            backend: backend.into(),
            access,
            entries: intent.map(|s| s.values).unwrap_or_default(),
            applied: 0,
        }
    }

    fn stateless(&mut self, options: Vec<SessionConfigOption>, writable: bool) -> Option<Response> {
        let info = SessionCapabilities {
            session_id: String::new(),
            models: None,
            modes: None,
            config_options: Some(options),
        };
        let result = self.step(&info, writable);
        self.applied = 0;
        match result {
            Ok(ControlFlow::Break(response)) => Some(response),
            Ok(ControlFlow::Continue(_)) | Err(Failure::Stale | Failure::InvalidChoice) => None,
            Err(err) => Some(Response::Failed(err)),
        }
    }

    fn step(
        &mut self,
        info: &SessionCapabilities,
        writable: bool,
    ) -> Result<ControlFlow<Response, (String, Wire)>, Failure> {
        let mut catalog =
            project_native_catalog(&self.backend, self.access, AcpModelSource::CliLocal, info)?;
        if catalog.options.is_empty() && self.entries.is_empty() {
            return Ok(ControlFlow::Break(Response::NoCapability));
        }
        for option in &mut catalog.options {
            // Legacy model/mode setters only ACK and cannot prove a new dependent catalog.
            if !writable || !matches!(option.address, AcpNativeAddress::Config(_)) {
                option.read_only.get_or_insert(AcpNativeReadOnly::ConnectionRequired);
                if let AcpNativeKind::Select(choices) = &mut option.kind {
                    choices.retain(
                        |c| matches!(&option.current,Some(AcpNativeValue::Select(id)) if id==&c.id),
                    );
                }
            }
        }
        let lookup =
            |entry: &AcpNativeEntry| catalog.options.iter().find(|o| o.address == entry.address);
        if self.applied == 0 {
            let model = |entry: &AcpNativeEntry| {
                lookup(entry).is_some_and(|o| o.category.as_deref() == Some("model"))
            };
            self.entries.sort_by_key(|entry| !model(entry));
            if self.entries.iter().filter(|entry| model(entry)).count() > 1 {
                return Err(Failure::Duplicate);
            }
        }
        for (index, entry) in self.entries.iter().enumerate() {
            let option = lookup(entry).ok_or(Failure::Stale)?;
            if option.read_only == Some(AcpNativeReadOnly::ConnectionRequired) {
                return Err(Failure::PreviewUnavailable);
            }
            catalog.validate_selection(&AcpNativeSelection {
                backend: self.backend.clone(),
                values: vec![entry.clone()],
            })?;
            if option.current.as_ref() == Some(&entry.value) {
                continue;
            }
            if index < self.applied {
                return Err(Failure::Stale);
            }
            let AcpNativeAddress::Config(id) = &entry.address else {
                return Err(Failure::PreviewUnavailable);
            };
            let value = match &entry.value {
                AcpNativeValue::Boolean(v) => Wire::boolean(*v),
                AcpNativeValue::Select(v) => Wire::value_id(v.clone()),
            };
            self.applied = index + 1;
            return Ok(ControlFlow::Continue((id.clone(), value)));
        }
        Ok(ControlFlow::Break(Response::Catalog(catalog)))
    }
}

#[cfg(test)]
#[path = "discovery_tests.rs"]
mod discovery_tests;
