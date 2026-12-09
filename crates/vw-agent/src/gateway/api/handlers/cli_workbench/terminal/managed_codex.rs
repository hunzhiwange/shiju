use std::{io::Read, os::unix::fs::PermissionsExt, path::PathBuf};

use llm_runtime::acp::model_source::{
    self,
    drivers::codex,
    profile::{AcpLaunchProfile, REFERENCE_ENV},
};
use uuid::Uuid;
use vw_agent_apps::sessions::providers::codex::native_reference;

use super::*;
use crate::model_relay::{RelayServer, managed_model_backend};

const ENGINE: &str = "@openai/codex-darwin-arm64/vendor/aarch64-apple-darwin/bin/codex";
// The native binary from @openai/codex@0.175.0-darwin-arm64.
const ENGINE_SHA256: &str = "6cfdeff82cf52e5495ccb87d4a319c212f8e1f547c80eb085fba5845598a28b8";

fn installed_runtime() -> Result<(String, PathBuf), WorkbenchError> {
    let (adapter, _) = acp_agent_registry::reviewed_agent_command("codex")
        .ok()
        .flatten()
        .ok_or_else(unavailable)?;
    let modules =
        FsPath::new(&adapter).parent().and_then(FsPath::parent).ok_or_else(unavailable)?;
    let executable = modules.join(ENGINE);
    if executable.canonicalize().ok().as_deref() != Some(executable.as_path())
        || !executable
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
    {
        return Err(unavailable());
    }
    let mut file = std::fs::File::open(&executable).map_err(|_| unavailable())?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|_| unavailable())?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    if hex::encode(digest.finalize()) != ENGINE_SHA256 {
        return Err(unavailable());
    }
    Ok((adapter, executable))
}

pub(in super::super::super) async fn supported_targets(
    scope: &ProjectScope,
    directories: &std::collections::HashSet<String>,
) -> Vec<CliWorkbenchTarget> {
    let Ok(Ok((_, executable))) = tokio::task::spawn_blocking(installed_runtime).await else {
        return Vec::new();
    };
    let directories = directories.clone();
    let tenant = scope.tenant_scope().clone();
    let launch_tenant = tenant.clone();
    let directory = tokio::task::spawn_blocking(move || {
        // Host authorization and the cwd check are independent of the model.
        let target = CliWorkbenchTarget::ManagedCodex { model: String::new() };
        let mut directories: Vec<_> = directories.into_iter().collect();
        directories.sort_unstable();
        directories.into_iter().find(|directory| {
            gateway_agent_apps::launch::workbench_managed_codex_command(
                &launch_tenant,
                &target,
                directory,
                executable.clone(),
            )
            .is_ok()
        })
    })
    .await;
    let Ok(Some(directory)) = directory else { return Vec::new() };
    let project_id = scope.project_id().as_ref().to_owned();
    Host::with_tenant_instance(tenant, directory, move || {
        Box::pin(async move {
            if agent_project::instance::project().is_none_or(|actual| actual.id != project_id) {
                return Ok(Vec::new());
            }
            crate::provider::provider::ensure_host();
            let catalog =
                crate::provider::provider::list_without_account_discovery().await.map_err(
                    |_| gateway_types::ApiError::internal("gateway model catalog unavailable"),
                )?;
            let mut models: Vec<_> = catalog
                .into_values()
                .flat_map(|provider| provider.models.into_values())
                .filter(supports_model)
                .map(|model| format!("{}/{}", model.provider_id, model.id))
                .filter(|model| model_parts(model).is_some())
                .collect();
            models.sort_unstable();
            models.dedup();
            Ok(models.into_iter().map(|model| CliWorkbenchTarget::ManagedCodex { model }).collect())
        })
    })
    .await
    .unwrap_or_default()
}

fn supports_model(model: &model_types::Model) -> bool {
    use model_transport::routing_selection::{Execution, relay_conversions, select};
    use provider_protocol_routes::RouteCapability::{Streaming, Text, Tools};
    model.status == "active"
        && model.capabilities.toolcall
        && select(
            model,
            model_protocols::ModelProtocol::Responses,
            &[Text, Streaming, Tools],
            &relay_conversions(true),
            Execution::Relay,
        )
        .is_ok()
}

fn model_parts(selected: &str) -> Option<(&str, &str)> {
    let (provider, model) = selected.split_once('/')?;
    (!provider.is_empty()
        && !model.is_empty()
        && provider != "acp"
        && selected.len() <= 512
        && !selected.chars().any(|c| c.is_whitespace() || c.is_control()))
    .then_some((provider, model))
}

pub(super) struct Launch {
    pub(super) executable: PathBuf,
    pub(super) profile: AcpLaunchProfile,
    endpoint: String,
    connection_id: Option<String>,
}

pub(super) async fn prepare(
    scope: &ProjectScope,
    directory: &str,
    id: &str,
    model: &str,
    recovery: bool,
) -> Result<Launch, WorkbenchError> {
    let invalid_model = || {
        error(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidRequest,
            "gateway model is unavailable for Codex",
        )
    };
    let (provider, model) = model_parts(model).ok_or_else(invalid_model)?;
    let (adapter, executable) = tokio::task::spawn_blocking(installed_runtime)
        .await
        .map_err(|_| unavailable())?
        .map_err(|_| codex_launch_error(StatusCode::FAILED_DEPENDENCY))?;
    let tenant = scope.tenant_scope().clone();
    let project_id = scope.project_id().as_ref().to_owned();
    let (provider, model, id) = (provider.to_owned(), model.to_owned(), id.to_owned());
    let directory = directory.to_owned();
    let (profile, endpoint, connection_id) =
        Host::with_tenant_instance(tenant.clone(), directory.clone(), move || {
            Box::pin(async move {
                let project = agent_project::instance::project()
                    .filter(|project| project.id == project_id)
                    .ok_or_else(|| gateway_types::ApiError::not_found("project context changed"))?;
                let resolved = resolve_launch_model(&provider, &model).await?;
                let context = agent_project::instance::Context {
                    directory: directory.clone(),
                    worktree: agent_project::instance::worktree(),
                    project,
                };
                let config = crate::config::schema::AcpAgentConfig {
                    command: adapter,
                    ..Default::default()
                };
                let identity =
                    model_source::launch_identity(tenant, project_id, "codex", &resolved, &id);
                let mut profile =
                    model_source::prepare_profile("codex", &config, &resolved, identity, || {
                        agent_paths::paths().state.clone()
                    })
                    .map_err(|_| {
                        gateway_types::ApiError::bad_request("gateway model unavailable")
                    })?;
                if recovery {
                    model_source::drivers::launch_route("codex", &profile).map_err(|_| {
                        gateway_types::ApiError::bad_request("gateway model unavailable")
                    })?;
                }
                let backend = managed_model_backend(&resolved, profile.binding.identity(), None)
                    .await
                    .map_err(|status| gateway_types::ApiError {
                        status,
                        message: "model relay unavailable".into(),
                    })?;
                let relay = RelayServer::start_model(profile.binding.clone(), backend, context)
                    .await
                    .map_err(|_| gateway_types::ApiError::internal("model relay unavailable"))?;
                let endpoint = format!("http://{}", relay.address());
                profile.attach_server(relay);
                if !recovery {
                    model_source::configure_profile(
                        "codex",
                        &mut profile,
                        &endpoint,
                        &directory,
                        &Default::default(),
                    )
                    .await
                    .map_err(|_| {
                        gateway_types::ApiError::bad_request("gateway model unavailable")
                    })?;
                }
                let connection_id = resolved.connection().map(|connection| connection.id.clone());
                Ok((profile, endpoint, connection_id))
            })
        })
        .await
        .map_err(|cause| match (recovery, cause.status) {
            (true, StatusCode::NOT_FOUND) => error(
                StatusCode::GONE,
                ErrorCode::NotFound,
                "workbench recovery directory is unavailable",
            ),
            (true, StatusCode::BAD_REQUEST | StatusCode::FORBIDDEN | StatusCode::CONFLICT) => {
                error(
                    StatusCode::FORBIDDEN,
                    ErrorCode::Unauthorized,
                    "gateway model is unavailable for Codex",
                )
            }
            (true, _) => unavailable(),
            (false, _) => invalid_model(),
        })?;
    Ok(Launch { executable, profile, endpoint, connection_id })
}

async fn resolve_launch_model(
    provider: &str,
    model: &str,
) -> Result<model_types::Model, gateway_types::ApiError> {
    let unavailable = || gateway_types::ApiError::bad_request("gateway model unavailable");
    let resolved =
        crate::provider::provider::get_model(provider, model).await.map_err(|_| unavailable())?;
    if resolved.provider_id != provider || resolved.id != model || resolved.status != "active" {
        return Err(unavailable());
    }
    Ok(resolved)
}

pub(super) fn recovery_command(
    scope: &ProjectScope,
    target: &CliWorkbenchTarget,
    directory: &str,
    launch: &Launch,
    reference: Option<(Uuid, &str)>,
) -> Result<gateway_agent_apps::launch::WorkbenchCodexLaunch, WorkbenchError> {
    let installation_id = hex::encode(Sha256::digest(
        serde_json::to_vec(&(&launch.executable, ENGINE_SHA256)).map_err(|_| unavailable())?,
    ));
    if reference.is_some_and(|(_, expected)| expected != installation_id.as_str()) {
        return Err(codex_launch_error(StatusCode::FAILED_DEPENDENCY));
    }
    let expected = reference.map(|(id, _)| id);
    // This runs the same tenant/host authorization as each ordinary managed launch.
    let mut command = gateway_agent_apps::launch::workbench_managed_codex_command(
        scope.tenant_scope(),
        target,
        directory,
        launch.executable.clone(),
    )
    .map_err(launch_error)?;
    let history_root =
        history_home(&agent_paths::paths().state, &launch.profile, launch.connection_id.as_deref())
            .map_err(|_| codex_launch_error(StatusCode::PRECONDITION_FAILED))?;
    let verified_rollout = expected
        .map(|id| {
            native_reference::find(&history_root, id, FsPath::new(directory)).map_err(|cause| {
                codex_launch_error(if cause.kind() == std::io::ErrorKind::NotFound {
                    StatusCode::NOT_FOUND
                } else {
                    StatusCode::UNPROCESSABLE_ENTITY
                })
            })
        })
        .transpose()?;
    if let Some(id) = expected {
        command.arg("resume").arg(id.to_string());
    }
    apply_relay(&mut command, &launch.profile, &launch.endpoint, &history_root)
        .map_err(|_| unavailable())?;
    Ok(gateway_agent_apps::launch::WorkbenchCodexLaunch {
        command,
        installation_id,
        history_root,
        verified_rollout,
    })
}

fn history_home(
    state: &FsPath,
    profile: &AcpLaunchProfile,
    connection_id: Option<&str>,
) -> anyhow::Result<PathBuf> {
    let reference = profile
        .config()
        .env
        .get(REFERENCE_ENV)
        .and_then(|reference| reference.strip_prefix("vw-session-model:"))
        .filter(|value| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| anyhow::anyhow!("invalid Codex history reference"))?;
    // The tenant DTO omits the gateway-authenticated user from serialization.
    let user = profile.binding.identity().tenant.user_id().as_ref();
    let key = hex::encode(Sha256::digest(serde_json::to_vec(&(reference, user, connection_id))?));
    let history = state.canonicalize()?.join("workbench-managed-codex").join(key);
    codex::ensure_private_history(profile, &history)?;
    // Codex opens its own config and databases inside this directory.
    for entry in std::fs::read_dir(&history)? {
        anyhow::ensure!(!entry?.file_type()?.is_symlink(), "redirected Codex history entry");
    }
    Ok(history)
}

fn apply_relay(
    command: &mut std::process::Command,
    profile: &AcpLaunchProfile,
    endpoint: &str,
    history_home: &FsPath,
) -> anyhow::Result<()> {
    command
        .args(codex::native_relay_args(profile, endpoint)?)
        .env("CODEX_HOME", history_home)
        .env("SHIJU_CODEX_RELAY_TOKEN", profile.binding.bearer_token());
    Ok(())
}

#[cfg(test)]
#[path = "managed_codex_tests.rs"]
mod tests;
