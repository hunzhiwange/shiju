use crate::execute;
use app_discovery::{
    read::{self, LocalReadEnvironment},
    registry::NativeCliRegistry,
};
use app_lifecycle::{
    native_cli::{self as lifecycle_cli, InstallEnvironment},
    process, update,
};
use std::path::{Component, Path, PathBuf};
use vw_api_app_identity::{
    AppId, AppInstallation, AppInstallationEnvironment, AppInstallationId, AppInstallationReport,
    AppInstallationRuntimeStatus, AppInstallationSource,
};
use vw_api_app_operations::{
    AppActionPreviewRequest, AppActionTarget, AppLifecycleAction, OpenCodeCliStatus,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostExecutionEnvironment {
    pub shell_paths: Vec<PathBuf>,
    pub registry_path: PathBuf,
    pub may_install: bool,
    pub may_update: bool,
}

impl HostExecutionEnvironment {
    pub fn new(shell_paths: Vec<PathBuf>, registry_path: PathBuf) -> Self {
        Self { shell_paths, registry_path, may_install: true, may_update: true }
    }

    pub fn with_permissions(mut self, may_install: bool, may_update: bool) -> Self {
        self.may_install = may_install;
        self.may_update = may_update;
        self
    }
}

pub type WriteEnvironment = HostExecutionEnvironment;

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub request: AppActionPreviewRequest,
    pub source: AppInstallationSource,
    action: Action,
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Install { program: String, args: Vec<String> },
    Update(update::UpdatePlan),
    Uninstall(execute::UninstallPlan),
}

pub(super) fn validate_environments(
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
) -> Result<(), String> {
    if !cfg!(unix) {
        return Err("local POSIX lifecycle executor required".into());
    }
    if env.host_id.trim().is_empty() || env.host_id.contains('\0') {
        return Err("valid host identifier required".into());
    }
    for path in [&env.home, &env.applications, &exec.registry_path] {
        if !is_clean_absolute(path) {
            return Err("absolute administrator paths required".into());
        }
    }
    if !env.home.is_dir() {
        return Err("execution host home unavailable".into());
    }
    if exec.registry_path.parent().is_none()
        || exec.registry_path.file_name().is_none()
        || has_acp_runtime(&exec.registry_path)
    {
        return Err("invalid native CLI registry path".into());
    }
    match std::fs::symlink_metadata(&exec.registry_path) {
        Ok(meta) if meta.file_type().is_symlink() || meta.is_dir() => {
            return Err("invalid native CLI registry path".into());
        }
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("native CLI registry unavailable".into()),
    }
    if env.search_paths.len() > 64
        || env.search_paths.iter().any(|p| !is_clean_absolute(p))
        || exec.shell_paths.iter().any(|p| !is_clean_absolute(p))
    {
        return Err("absolute administrator paths required".into());
    }
    Ok(())
}

pub(super) fn is_clean_absolute(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    !bytes.is_empty()
        && !bytes.iter().any(|b| matches!(b, b'\0' | b'\r' | b'\n'))
        && path.is_absolute()
        && !path.components().any(|c| matches!(c, Component::ParentDir))
}

pub(super) fn has_acp_runtime(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str().eq_ignore_ascii_case("acp-runtime"))
}

pub fn discover(app: AppId, env: &LocalReadEnvironment) -> Result<AppInstallationReport, String> {
    let mut report = read::read(app, env).map_err(|_| "host discovery unavailable".to_owned())?;
    native_cli::promote_verified_npm_sources(&mut report.installations);
    Ok(report)
}

#[path = "local_native_cli.rs"]
mod native_cli;
pub use native_cli::{native_cli_releases, native_cli_status, register_native_cli};

pub fn open_code_cli_status(
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
) -> Result<OpenCodeCliStatus, String> {
    let status = native_cli_status(AppId::OpenCode, env, exec)?;
    Ok(OpenCodeCliStatus {
        installations: status.installations,
        managed_installation: status.managed_installation,
        can_install: status.can_install,
    })
}

pub fn scoped_discover(
    app: AppId,
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
) -> Result<AppInstallationReport, String> {
    validate_environments(env, exec)?;
    native_cli::discover_report(app, env, exec)
}

fn selected(
    report: &AppInstallationReport,
    id: &AppInstallationId,
) -> Result<AppInstallation, String> {
    let inst = report.installations.iter().find(|i| &i.id == id).ok_or("installation not found")?;
    if inst.source == AppInstallationSource::Unknown {
        return Err("unverified installation source".into());
    }
    Ok(inst.clone())
}

pub fn preview(
    request: AppActionPreviewRequest,
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
) -> Result<Plan, String> {
    preview_with_node(request, env, exec, node_preflight::check)
}

fn preview_with_node(
    request: AppActionPreviewRequest,
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
    node_check: impl FnOnce(&AppInstallation, &LocalReadEnvironment) -> Result<(), String>,
) -> Result<Plan, String> {
    validate_environments(env, exec)?;
    if request.app_id == AppId::ShiJu {
        return Err(native_cli::employee::OFFICIAL_UPDATER_REQUIRED.into());
    }
    let _entry = native_cli::entry(request.app_id)?;
    if request.target.cli_version().is_some() {
        return Err("fixed native CLI version selection is no longer supported".into());
    }
    let report = native_cli::discover_report(request.app_id, env, exec)?;
    let companions = native_cli::collect_companions(env, &report.installations);
    let (source, action) = match (&request.action, &request.target) {
        (AppLifecycleAction::Install, AppActionTarget::Environment { environment }) => {
            if !exec.may_install {
                return Err("install permission required".into());
            }
            let local = if cfg!(target_os = "macos") {
                AppInstallationEnvironment::Macos
            } else {
                AppInstallationEnvironment::Linux
            };
            if environment != &local {
                return Err("local environment executor required".into());
            }
            if !report.installations.is_empty() {
                return Err("installation already exists".into());
            }
            let recipe =
                lifecycle_cli::official_install_command(request.app_id, InstallEnvironment::Posix)
                    .ok_or("application has no reviewed official installation recipe")?;
            let program = native_cli::resolve_install_program(recipe.program, env)?;
            let source = if matches!(recipe.program, "npm" | "uv") {
                AppInstallationSource::System
            } else {
                AppInstallationSource::Native
            };
            (source, Action::Install { program, args: recipe.args })
        }
        (AppLifecycleAction::Update, AppActionTarget::Installation { installation_id }) => {
            if !exec.may_update {
                return Err("update permission required".into());
            }
            let inst = selected(&report, installation_id)?;
            node_check(&inst, env)?;
            let plan =
                update::plan(&report, installation_id, &companions).map_err(str::to_owned)?;
            (inst.source, Action::Update(plan))
        }
        (AppLifecycleAction::Uninstall, AppActionTarget::Installation { installation_id }) => {
            let inst = selected(&report, installation_id)?;
            (inst.source, Action::Uninstall(execute::preview(&inst, &companions, None)?))
        }
        _ => return Err("incompatible lifecycle target".into()),
    };
    Ok(Plan { request, source, action })
}

pub fn run(
    plan: Plan,
    env: LocalReadEnvironment,
    exec: HostExecutionEnvironment,
) -> Result<(), String> {
    native_cli::check_cancellation()?;
    let fresh = preview(plan.request.clone(), &env, &exec)?;
    if fresh != plan {
        return Err("installation changed since preview".into());
    }
    let (program, args, extra_env, path_prefix) = match &plan.action {
        Action::Install { program, args } => (program.clone(), args.clone(), Vec::new(), None),
        Action::Update(p) => (
            p.command.program.clone(),
            p.command.args.clone(),
            p.command.env.clone(),
            Some(p.command.path_prefix.as_str()),
        ),
        Action::Uninstall(_) => return Err("uninstall must use its coordinated executor".into()),
    };
    let mut command = process::command(&program, &args, &extra_env, path_prefix)?;
    process::HostProcessEnvironment::new(env.home.clone(), env.search_paths.clone())
        .apply(&mut command)?;
    process::run_command(command)?;

    let postflight_env = native_cli::postflight_read_environment(&env);
    let result = native_cli::discover_report(plan.request.app_id, &postflight_env, &exec)?;
    if let Action::Update(preview) = &plan.action
        && !preview.verify_result(&result)
    {
        return Err("selected installation postcondition failed".into());
    }
    let registered_target = match &plan.request.target {
        AppActionTarget::Installation { installation_id } => result
            .installations
            .iter()
            .find(|i| {
                &i.id == installation_id
                    && i.runtime_status == AppInstallationRuntimeStatus::Runnable
            })
            .or_else(|| {
                result
                    .installations
                    .iter()
                    .find(|i| i.runtime_status == AppInstallationRuntimeStatus::Runnable)
            }),
        _ => result
            .installations
            .iter()
            .find(|i| i.runtime_status == AppInstallationRuntimeStatus::Runnable),
    }
    .ok_or("installation postcondition failed")?;
    NativeCliRegistry::new(&exec.registry_path)
        .set(&env.host_id, plan.request.app_id, Path::new(&registered_target.path))
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn uninstall<G>(
    plan: Plan,
    env: LocalReadEnvironment,
    exec: HostExecutionEnvironment,
    authorize: G,
) -> Result<(), String>
where
    G: FnOnce() -> Result<(), String> + Send + 'static,
{
    let Action::Uninstall(removal) = plan.action else {
        return Err("uninstall plan required".into());
    };
    let AppActionTarget::Installation { installation_id } = plan.request.target else {
        return Err("installation required".into());
    };
    let removed_installation = removal.installation().clone();
    let app_id = plan.request.app_id;
    let host_id = env.host_id.clone();
    let registry_path = exec.registry_path.clone();
    let process_env =
        process::HostProcessEnvironment::new(env.home.clone(), env.search_paths.clone());
    execute::uninstall_in_host(
        removal,
        true,
        move || {
            authorize()?;
            validate_environments(&env, &exec)?;
            let report = native_cli::discover_report(app_id, &env, &exec)?;
            let companions = native_cli::collect_companions(&env, &report.installations);
            Ok((selected(&report, &installation_id)?, companions, None))
        },
        process_env,
    )
    .await?;

    let registry = NativeCliRegistry::new(&registry_path);
    if let Ok(Some(registered)) = registry.get(&host_id, app_id) {
        let matches_entry = registered == Path::new(&removed_installation.path);
        let matches_real = removed_installation
            .real_path
            .as_deref()
            .is_some_and(|real| registered == Path::new(real));
        if matches_entry || matches_real || !registered.exists() {
            let _ = registry.remove(&host_id, app_id);
        }
    }
    Ok(())
}

#[path = "local_node.rs"]
mod node_preflight;
#[cfg(test)]
#[path = "local_node_tests.rs"]
mod node_tests;

#[cfg(test)]
#[path = "local_native_cli_tests.rs"]
mod native_cli_tests;
