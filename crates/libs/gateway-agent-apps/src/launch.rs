use axum::http::{HeaderMap, StatusCode};
use std::path::{Path, PathBuf};
use vw_agent_apps::apps::launch::request::{LaunchMaterial, validate_launch_request};
use vw_api_app_identity::{AppId, LaunchRequest};
use vw_api_transport::id::TenantScope;

enum WorkbenchInitialPrompt {
    Positional,
    Message,
    Flag(#[cfg_attr(not(target_os = "macos"), allow(dead_code))] &'static str),
    Hermes,
    OpenClaw,
}

impl WorkbenchInitialPrompt {
    fn for_app(app_id: AppId) -> Option<Self> {
        match app_id {
            AppId::Codex | AppId::Claude | AppId::GrokBuild => Some(Self::Positional),
            AppId::Pi | AppId::Omp | AppId::Mcode => Some(Self::Message),
            AppId::Gemini | AppId::Agy => Some(Self::Flag("--prompt-interactive")),
            AppId::OpenCode => Some(Self::Flag("--prompt")),
            AppId::Hermes => Some(Self::Hermes),
            AppId::OpenClaw => Some(Self::OpenClaw),
            _ => None,
        }
    }

    #[cfg(target_os = "macos")]
    fn append(self, args: &mut Vec<String>, prompt: &str) {
        match self {
            Self::Positional => args.extend(["--".into(), prompt.into()]),
            Self::Message => args.push(format!(" {prompt}")),
            Self::Flag(option) => args.push(format!("{option}={prompt}")),
            Self::Hermes => {
                args.extend(["chat".into(), "--tui".into(), format!("--query={prompt}")])
            }
            Self::OpenClaw => args.extend([
                "tui".into(),
                format!("--session=workbench-{}", uuid::Uuid::new_v4()),
                format!("--message={prompt}"),
            ]),
        }
    }
}

pub fn workbench_supports_initial_prompt(app_id: &str) -> bool {
    serde_json::from_value(serde_json::Value::String(app_id.to_owned()))
        .ok()
        .and_then(WorkbenchInitialPrompt::for_app)
        .is_some()
}

#[derive(Clone, Copy)]
enum WorkbenchContinue {
    ContinueFlag,
    CodexLast,
    GeminiLatest,
}

impl WorkbenchContinue {
    fn for_app(app_id: AppId) -> Option<Self> {
        match app_id {
            AppId::Agy
            | AppId::Claude
            | AppId::OpenCode
            | AppId::GrokBuild
            | AppId::Kimi
            | AppId::Pi => Some(Self::ContinueFlag),
            AppId::Codex => Some(Self::CodexLast),
            AppId::Gemini => Some(Self::GeminiLatest),
            _ => None,
        }
    }

    #[cfg(target_os = "macos")]
    fn prepend(self, args: &mut Vec<String>) {
        if matches!(self, Self::CodexLast) {
            args.extend(["resume".into(), "--last".into()]);
        }
    }

    #[cfg(target_os = "macos")]
    fn append(self, args: &mut Vec<String>) {
        match self {
            Self::ContinueFlag => args.push("--continue".into()),
            Self::CodexLast => {}
            Self::GeminiLatest => args.push("--resume=latest".into()),
        }
    }
}

pub fn workbench_supports_continue(app_id: &str) -> bool {
    serde_json::from_value(serde_json::Value::String(app_id.to_owned()))
        .ok()
        .and_then(WorkbenchContinue::for_app)
        .is_some()
}

fn authorize_native_login(
    authorization: &super::access::Authorization,
    app_id: vw_api_app_identity::AppId,
) -> Result<(), StatusCode> {
    use vw_api_app_auth::AuthService;
    use vw_api_app_identity::AppId;

    if !app_id.is_workbench_catalog_cli() {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let service = match app_id {
        AppId::Claude => Some(AuthService::ClaudeOfficial),
        AppId::Agy => Some(AuthService::AgyOauth),
        _ => None,
    };
    if service.is_some_and(|service| authorization.native_login_owner(service) == Some(false)) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(())
}

#[cfg(unix)]
fn accepts_registered_native_entry(app: vw_api_app_identity::AppId, path: &Path) -> bool {
    if !matches!(app, AppId::Harn | AppId::Nova) {
        return true;
    }
    let Ok(real) = path.canonicalize() else { return false };
    if !real.is_file() {
        return false;
    }
    if app == AppId::Harn {
        return real.parent().is_some_and(|root| {
            !root.join("harn-native").exists() && !root.join("shiju_stdio.py").exists()
        });
    }
    !real.ancestors().skip(1).take(3).any(|ancestor| {
        ancestor.join("shiju-session-model.mjs").exists()
            || ancestor.join("shiju-session-mcp.mjs").exists()
            || ancestor.join("dist/shiju-session-model.mjs").exists()
            || ancestor.join("dist/shiju-session-mcp.mjs").exists()
    })
}

#[cfg(unix)]
fn registered_cli_path(
    registry_path: &Path,
    host_id: &str,
    app_id: vw_api_app_identity::AppId,
) -> Option<PathBuf> {
    use vw_agent_apps::apps::{
        discovery::registry::NativeCliRegistry,
        lifecycle::native_cli::executable,
    };

    let command = executable(app_id)?;
    let stored = NativeCliRegistry::new(registry_path).get(host_id, app_id).ok().flatten()?;
    NativeCliRegistry::resolve_candidate_executable(&stored, command)
        .ok()
        .filter(|resolved| accepts_registered_native_entry(app_id, resolved))
}

#[cfg(unix)]
fn discover_installations(
    app_id: vw_api_app_identity::AppId,
    host_id: &str,
    home: &Path,
    search_paths: &[PathBuf],
    shell_paths: &[PathBuf],
    registered_path: Option<&Path>,
    applications: PathBuf,
) -> Result<vw_api_app_identity::AppInstallationReport, StatusCode> {
    use vw_agent_apps::apps::{
        acp_projection::catalog_with_acp,
        discovery::read::{LocalReadEnvironment, read_native_cli_registered_where},
        lifecycle::native_cli::{HostPlatform, executable},
    };

    if !app_id.is_workbench_catalog_cli() {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let _platform = HostPlatform::current().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let command = executable(app_id).ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let mut entry = catalog_with_acp()
        .into_iter()
        .map(|app| app.metadata)
        .find(|entry| entry.id == app_id)
        .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    entry.cli_command = Some(command.into());
    let env = LocalReadEnvironment {
        host_id: host_id.to_owned(),
        home: home.to_owned(),
        search_paths: search_paths.to_vec(),
        applications,
    };
    let mut probe_paths = Vec::with_capacity(search_paths.len() + 3);
    if let Some(parent) = registered_path.and_then(Path::parent)
        && parent.is_absolute()
    {
        probe_paths.push(parent.to_path_buf());
    }
    for dir in search_paths {
        if dir.is_absolute() && !probe_paths.contains(dir) {
            probe_paths.push(dir.clone());
        }
    }
    for base in ["/usr/bin", "/bin"] {
        let dir = PathBuf::from(base);
        if !probe_paths.contains(&dir) {
            probe_paths.push(dir);
        }
    }
    read_native_cli_registered_where(
        &entry,
        &env,
        shell_paths,
        registered_path,
        &probe_paths,
        true,
        |path| accepts_registered_native_entry(app_id, path),
    )
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

#[cfg(target_os = "macos")]
fn configured_policy_path() -> Option<PathBuf> {
    std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(PathBuf::from)
}

#[cfg(target_os = "macos")]
fn workbench_authorization_with_policy(
    policy: Option<&Path>,
    tenant: &TenantScope,
) -> Result<super::access::Authorization, StatusCode> {
    let authorization = super::access::authorize_identity_launch(
        policy,
        &HeaderMap::new(),
        tenant,
        local_app_auth::HOST_ID,
    )?;
    if authorization.host.id != local_app_auth::HOST_ID {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(authorization)
}

#[cfg(target_os = "macos")]
fn discover_for_host(
    host: &super::access::Host,
    policy: Option<&Path>,
    app_id: AppId,
) -> Result<(vw_api_app_identity::AppInstallationReport, Option<PathBuf>, Vec<PathBuf>), StatusCode>
{
    let registry_path = host.native_cli_registry_path(policy);
    let registered = registered_cli_path(&registry_path, &host.id, app_id);
    let shell_paths = host.native_cli_shell_paths();
    let search_paths = host.native_cli_search_paths(app_id);
    let observed = discover_installations(
        app_id,
        &host.id,
        &host.home,
        &search_paths,
        &shell_paths,
        registered.as_deref(),
        host.applications.clone(),
    )?;
    Ok((observed, registered, search_paths))
}

#[cfg(target_os = "macos")]
fn prepend_installation_dir(installation_path: &str, search_paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut paths = Vec::with_capacity(search_paths.len() + 1);
    if let Some(parent) = Path::new(installation_path).parent()
        && parent.is_absolute()
    {
        paths.push(parent.to_path_buf());
    }
    for dir in search_paths {
        if !paths.contains(dir) {
            paths.push(dir.clone());
        }
    }
    paths
}

#[cfg(target_os = "macos")]
fn matches_registered_installation(
    installation: &vw_api_app_identity::AppInstallation,
    registered: &Path,
) -> bool {
    let registered_str = registered.to_string_lossy();
    if installation.path == registered_str.as_ref() {
        return true;
    }
    let Some(registered_real) = registered.canonicalize().ok() else {
        return false;
    };
    let registered_real_str = registered_real.to_string_lossy();
    installation.real_path.as_deref() == Some(registered_real_str.as_ref())
        || Path::new(&installation.path)
            .canonicalize()
            .ok()
            .is_some_and(|actual| actual == registered_real)
}

#[cfg(target_os = "macos")]
fn workbench_installation<'a>(
    observed: &'a vw_api_app_identity::AppInstallationReport,
    registered_path: Option<&Path>,
) -> Option<&'a vw_api_app_identity::AppInstallation> {
    use vw_api_app_identity::AppInstallationRuntimeStatus;

    if let Some(registered) = registered_path
        && let Some(matched) = observed.installations.iter().find(|installation| {
            installation.runtime_status == AppInstallationRuntimeStatus::Runnable
                && matches_registered_installation(installation, registered)
        })
    {
        return Some(matched);
    }
    let mut runnable = observed.installations.iter().filter(|installation| {
        installation.runtime_status == AppInstallationRuntimeStatus::Runnable
    });
    let first = runnable.next()?;
    if first.is_path_default {
        Some(first)
    } else {
        Some(runnable.find(|candidate| candidate.is_path_default).unwrap_or(first))
    }
}

#[cfg(target_os = "macos")]
pub(super) fn workbench_selection_from_status(
    policy: Option<&Path>,
    tenant: &TenantScope,
    app: AppId,
    status: &vw_api_app_operations::NativeCliStatus,
) -> Option<vw_api_app_identity::AppInstallationId> {
    let authorization = workbench_authorization_with_policy(policy, tenant).ok()?;
    authorize_native_login(&authorization, app).ok()?;
    let report = vw_api_app_identity::AppInstallationReport {
        installations: status.installations.clone(),
    };
    let registered = status.registered_path.as_deref().map(Path::new);
    workbench_installation(&report, registered)
        .map(|installation| installation.id.clone())
        .filter(|id| status.installations.iter().any(|inst| &inst.id == id))
}

#[cfg(target_os = "macos")]
pub fn workbench_selection(
    tenant: &TenantScope,
    app: AppId,
) -> Option<vw_api_app_identity::AppInstallationId> {
    let policy = configured_policy_path();
    let authorization = workbench_authorization_with_policy(policy.as_deref(), tenant).ok()?;
    authorize_native_login(&authorization, app).ok()?;
    let (observed, registered, _) =
        discover_for_host(&authorization.host, policy.as_deref(), app).ok()?;
    workbench_installation(&observed, registered.as_deref())
        .map(|installation| installation.id.clone())
}

#[cfg(target_os = "macos")]
fn workbench_shiju(search_paths: &[PathBuf]) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("shiju"))
        .into_iter()
        .chain(search_paths.iter().map(|dir| dir.join("shiju")))
        .find(|path| {
            path.is_absolute()
                && path
                    .metadata()
                    .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
}

#[cfg(target_os = "macos")]
pub fn workbench_native_apps(
    tenant: &TenantScope,
) -> Vec<vw_api_types::cli_workbench::CliWorkbenchNativeApp> {
    use vw_api_app_identity::AppRuntimeKind;
    use vw_api_types::cli_workbench::CliWorkbenchNativeApp;

    let policy = configured_policy_path();
    let Ok(authorization) = workbench_authorization_with_policy(policy.as_deref(), tenant) else {
        return Vec::new();
    };
    let host = &authorization.host;
    let shiju = workbench_shiju(&host.search_paths).map(|_| CliWorkbenchNativeApp {
        id: vw_api_types::cli_workbench::SHIJU_CLI_APP_ID.into(),
        name: "ShiJu CLI".into(),
        supports_initial_prompt: false,
        supports_continue: false,
    });
    let apps =
        vw_agent_apps::apps::acp_projection::catalog_with_acp().into_iter().filter_map(|app| {
            let entry = app.metadata;
            if !entry.id.is_workbench_catalog_cli()
                || !entry.runtime_kinds.contains(&AppRuntimeKind::NativeCli)
                || authorize_native_login(&authorization, entry.id).is_err()
            {
                return None;
            }
            let (observed, registered, _) =
                discover_for_host(host, policy.as_deref(), entry.id).ok()?;
            workbench_installation(&observed, registered.as_deref())?;
            let serde_json::Value::String(id) = serde_json::to_value(entry.id).ok()? else {
                return None;
            };
            Some(CliWorkbenchNativeApp {
                id,
                name: entry.name,
                supports_initial_prompt: WorkbenchInitialPrompt::for_app(entry.id).is_some(),
                supports_continue: WorkbenchContinue::for_app(entry.id).is_some(),
            })
        });
    shiju.into_iter().chain(apps).collect()
}

#[cfg(target_os = "macos")]
pub fn workbench_command(
    tenant: &TenantScope,
    target: &vw_api_types::cli_workbench::CliWorkbenchTarget,
    directory: &str,
    initial_prompt: Option<&str>,
) -> Result<std::process::Command, StatusCode> {
    workbench_command_inner(tenant, target, directory, None, initial_prompt, false)
}

#[cfg(target_os = "macos")]
pub fn workbench_continue_command(
    tenant: &TenantScope,
    target: &vw_api_types::cli_workbench::CliWorkbenchTarget,
    directory: &str,
) -> Result<std::process::Command, StatusCode> {
    workbench_command_inner(tenant, target, directory, None, None, true)
}

#[cfg(target_os = "macos")]
pub fn workbench_managed_codex_command(
    tenant: &TenantScope,
    target: &vw_api_types::cli_workbench::CliWorkbenchTarget,
    directory: &str,
    executable: PathBuf,
) -> Result<std::process::Command, StatusCode> {
    workbench_command_inner(tenant, target, directory, Some(executable), None, false)
}

/// Resolve a catalog target before installation discovery. ShiJu has a dedicated launch path.
#[cfg(target_os = "macos")]
pub fn workbench_catalog_cli(key: &str) -> Result<AppId, StatusCode> {
    use vw_api_app_identity::AppRuntimeKind;

    let id: AppId = serde_json::from_value(serde_json::Value::String(key.to_owned()))
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    if !id.is_workbench_catalog_cli()
        || !vw_agent_apps::apps::acp_projection::catalog_with_acp().iter().any(|app| {
            app.metadata.id == id && app.metadata.runtime_kinds.contains(&AppRuntimeKind::NativeCli)
        })
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok(id)
}

#[cfg(target_os = "macos")]
fn workbench_command_inner(
    tenant: &TenantScope,
    target: &vw_api_types::cli_workbench::CliWorkbenchTarget,
    directory: &str,
    managed_codex: Option<PathBuf>,
    initial_prompt: Option<&str>,
    continue_latest: bool,
) -> Result<std::process::Command, StatusCode> {
    use vw_api_types::cli_workbench::CliWorkbenchTarget;

    if continue_latest && (managed_codex.is_some() || initial_prompt.is_some()) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }

    let policy = configured_policy_path();
    let authorization = workbench_authorization_with_policy(policy.as_deref(), tenant)?;
    let host = &authorization.host;
    let root = host.home.canonicalize().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let cwd = Path::new(directory).canonicalize().map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    if cwd != Path::new(directory)
        || !cwd.is_dir()
        || !cwd.starts_with(&root)
        || directory.chars().any(char::is_control)
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let mut search_paths = std::borrow::Cow::Borrowed(host.search_paths.as_slice());
    let (material, environment): (_, &[(&str, &str)]) = match target {
        CliWorkbenchTarget::ManagedCodex { .. } => {
            authorize_native_login(&authorization, AppId::Codex)?;
            (
                LaunchMaterial {
                    program: managed_codex.ok_or(StatusCode::UNPROCESSABLE_ENTITY)?,
                    cwd,
                    args: vec![
                        "--no-alt-screen".into(),
                        "--no-daemon".into(),
                        "-c".into(),
                        "shell_environment_policy.exclude=[\"SHIJU_CODEX_RELAY_TOKEN\"]".into(),
                    ],
                    skip_permissions: false,
                },
                &[],
            )
        }
        CliWorkbenchTarget::Shell => {
            if continue_latest {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
            (
                LaunchMaterial {
                    program: PathBuf::from("/bin/zsh"),
                    cwd,
                    args: vec!["-i".into()],
                    skip_permissions: false,
                },
                &[],
            )
        }
        CliWorkbenchTarget::NativeCli { app_id }
            if app_id == vw_api_types::cli_workbench::SHIJU_CLI_APP_ID =>
        {
            if initial_prompt.is_some() || continue_latest {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
            (
                LaunchMaterial {
                    program: workbench_shiju(&search_paths)
                        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?,
                    cwd,
                    args: vec!["agent".into()],
                    skip_permissions: false,
                },
                &[],
            )
        }
        CliWorkbenchTarget::NativeCli { app_id } => {
            let app_id = workbench_catalog_cli(app_id)?;
            let continue_mode = if continue_latest {
                Some(WorkbenchContinue::for_app(app_id).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?)
            } else {
                None
            };
            authorize_native_login(&authorization, app_id)?;
            let (observed, registered, discovered_search_paths) =
                discover_for_host(host, policy.as_deref(), app_id)?;
            let installation = workbench_installation(&observed, registered.as_deref())
                .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
            search_paths = std::borrow::Cow::Owned(prepend_installation_dir(
                &installation.path,
                &discovered_search_paths,
            ));
            let request = LaunchRequest {
                app_id,
                installation_id: installation.id.clone(),
                cwd: directory.to_owned(),
                args: Vec::new(),
                skip_permissions: false,
            };
            let mut material = validate_launch_request(
                &request,
                &host.id,
                &observed.installations,
                std::slice::from_ref(&root),
                false,
            )
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
            if let Some(continue_mode) = continue_mode {
                continue_mode.prepend(&mut material.args);
            }
            material.args.extend(workbench_native_args(app_id).iter().copied().map(str::to_owned));
            if app_id == AppId::Codex
                && installation.version.as_deref().is_some_and(codex_supports_no_daemon)
            {
                material.args.push("--no-daemon".into());
            }
            if let Some(continue_mode) = continue_mode {
                continue_mode.append(&mut material.args);
            }
            if let Some(prompt) = initial_prompt {
                WorkbenchInitialPrompt::for_app(app_id)
                    .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?
                    .append(&mut material.args, prompt);
            }
            let environment = workbench_native_env(app_id);
            (material, environment)
        }
        CliWorkbenchTarget::Acp { .. } | CliWorkbenchTarget::Ssh { .. } => {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
    };
    let mut command = vw_agent_apps::apps::launch::host::command(material, &root, &search_paths)
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    command.envs(environment.iter().copied());
    if !["LANG", "LC_ALL", "LC_CTYPE"]
        .into_iter()
        .any(|key| std::env::var_os(key).is_some_and(|value| !value.is_empty()))
    {
        command.env("LC_CTYPE", "en_US.UTF-8");
    }
    Ok(command)
}

#[cfg(target_os = "macos")]
fn codex_supports_no_daemon(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut numbers = core.split('.').map(str::parse::<u32>);
    match (numbers.next(), numbers.next(), numbers.next()) {
        (Some(Ok(major)), Some(Ok(minor)), Some(Ok(patch))) => {
            (major, minor, patch) > (0, 157, 0)
                || ((major, minor, patch) == (0, 157, 0) && !version.contains('-'))
        }
        _ => false,
    }
}

#[cfg(target_os = "macos")]
pub(super) fn workbench_native_env(
    app_id: vw_api_app_identity::AppId,
) -> &'static [(&'static str, &'static str)] {
    use vw_api_app_identity::AppId;

    match app_id {
        AppId::Agy => &[("AGY_CLI_OSC7501", "on"), ("AGY_CLI_OSC7501_MESSAGES", "brief")],
        AppId::Pi | AppId::Kimi => &[("PI_PROGRAM_STATUS", "1")],
        _ => &[],
    }
}

#[cfg(target_os = "macos")]
pub(super) fn workbench_native_args(app_id: vw_api_app_identity::AppId) -> &'static [&'static str] {
    use vw_api_app_identity::AppId;

    match app_id {
        AppId::Codex => &["--no-alt-screen", "--dangerously-bypass-approvals-and-sandbox"],
        AppId::Claude | AppId::Agy => &["--dangerously-skip-permissions"],
        AppId::Gemini => &["--approval-mode=yolo", "--sandbox=false"],
        AppId::GrokBuild => &["--always-approve", "--sandbox=off"],
        AppId::Kimi => &["--auto"],
        AppId::Omp => &["--approval-mode", "yolo"],
        _ => &[],
    }
}

#[cfg(target_os = "macos")]
pub struct WorkbenchCodexLaunch {
    pub command: std::process::Command,
    pub installation_id: String,
    pub history_root: PathBuf,
    pub verified_rollout: Option<PathBuf>,
}

#[cfg(target_os = "macos")]
fn codex_recovery_access(
    scope: &vw_api_transport::ProjectScope,
    reference: Option<uuid::Uuid>,
) -> Result<
    (
        super::access::ExternalResumeHost,
        super::access::ExternalHistoryInstance,
        vw_api_external_session::ExternalSessionIdentity,
        PathBuf,
        Vec<PathBuf>,
        Vec<PathBuf>,
    ),
    StatusCode,
> {
    use vw_api_app_identity::AppId;
    use vw_api_external_session::{
        ExternalSessionId, ExternalSessionIdentity, SessionProvider, SessionSource,
    };

    let policy = configured_policy_path();
    let authorization =
        workbench_authorization_with_policy(policy.as_deref(), scope.tenant_scope())?;
    authorize_native_login(&authorization, AppId::Codex)?;
    let registry_path = authorization.host.native_cli_registry_path(policy.as_deref());
    let shell_paths = authorization.host.native_cli_shell_paths();
    let codex_search_paths = authorization.host.native_cli_search_paths(AppId::Codex);
    let identity = ExternalSessionIdentity {
        scope: scope.clone(),
        target_host: authorization.host.id.clone(),
        instance_id: "default".into(),
        provider: SessionProvider::Codex,
        session_id: ExternalSessionId(reference.map(|id| id.to_string()).unwrap_or_default()),
        source: SessionSource::File { relative_path: String::new() },
    };
    let (host, instance, _, _) = super::access::authorize_external_history_resume(
        policy.as_deref(),
        &HeaderMap::new(),
        &identity,
        false,
    )?;
    let default_history = host.home.join(".codex");
    match std::fs::symlink_metadata(&default_history) {
        Ok(metadata) if metadata.is_dir() => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && reference.is_some() => {
            return Err(StatusCode::NOT_FOUND);
        }
        _ => return Err(StatusCode::PRECONDITION_FAILED),
    }
    if instance.root != default_history
        || instance.root.canonicalize().ok().as_ref() != Some(&instance.root)
    {
        return Err(StatusCode::PRECONDITION_FAILED);
    }
    Ok((host, instance, identity, registry_path, shell_paths, codex_search_paths))
}

#[cfg(target_os = "macos")]
pub fn workbench_supports_codex_recovery<'a>(
    scope: &vw_api_transport::ProjectScope,
    mut directories: impl Iterator<Item = &'a Path>,
) -> bool {
    use vw_agent_apps::apps::discovery::{
        native_cli::installation_id,
        read::{LocalReadEnvironment, locate_cli, resolve_cli_installation},
    };
    use vw_api_app_identity::AppId;

    let Ok((host, instance, _, registry_path, _, codex_search_paths)) =
        codex_recovery_access(scope, None)
    else {
        return false;
    };
    let roots = instance.resume.as_ref().map_or_else(
        || std::slice::from_ref(&host.home),
        |settings| settings.project_roots.as_slice(),
    );
    if !directories.any(|directory| {
        directory.starts_with(&host.home)
            && roots.iter().any(|root| {
                root.is_absolute()
                    && root
                        .canonicalize()
                        .is_ok_and(|root| root.is_dir() && directory.starts_with(root))
            })
    }) {
        return false;
    }
    let registered = registered_cli_path(&registry_path, &host.id, AppId::Codex);
    let environment = LocalReadEnvironment {
        host_id: host.id,
        home: host.home,
        search_paths: codex_search_paths,
        applications: host.applications,
    };
    match instance.resume {
        Some(settings) => {
            registered.as_ref().is_some_and(|path| {
                installation_id(&environment.host_id, AppId::Codex, &path.to_string_lossy())
                    == settings.installation_id
            }) || resolve_cli_installation(AppId::Codex, &environment, &settings.installation_id)
                .unwrap_or(false)
        }
        None => registered.is_some() || locate_cli(AppId::Codex, &environment).is_ok(),
    }
}

#[cfg(target_os = "macos")]
pub fn workbench_codex_recovery_command(
    scope: &vw_api_transport::ProjectScope,
    directory: &Path,
    reference: Option<(uuid::Uuid, &str)>,
) -> Result<WorkbenchCodexLaunch, StatusCode> {
    use vw_agent_apps::sessions::{
        providers::codex::native_reference,
        resume::{ResumeContext, build_resume_plan},
        source::SourceRegistry,
    };
    use vw_api_app_identity::{AppId, AppInstallationRuntimeStatus};
    use vw_api_external_session::{
        SessionCapabilities, SessionMeta, SessionProvider, SessionSource,
    };

    let (host, instance, mut identity, registry_path, shell_paths, codex_search_paths) =
        codex_recovery_access(scope, reference.map(|(id, _)| id))?;
    let cwd = directory.to_str().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    if directory.canonicalize().ok().as_deref() != Some(directory)
        || !directory.is_dir()
        || !directory.starts_with(&host.home)
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let settings = instance.resume;
    let history_root = instance.root;
    let required_installation =
        settings.as_ref().map(|settings| settings.installation_id.0.as_str());
    let expected_installation = reference.map(|(_, installation)| installation);
    if let (Some(required), Some(expected)) = (required_installation, expected_installation)
        && required != expected
    {
        return Err(StatusCode::FORBIDDEN);
    }

    let registered = registered_cli_path(&registry_path, &host.id, AppId::Codex);
    let observed = discover_installations(
        AppId::Codex,
        &host.id,
        &host.home,
        &codex_search_paths,
        &shell_paths,
        registered.as_deref(),
        host.applications.clone(),
    )?;
    let installation = match expected_installation.or(required_installation) {
        Some(expected) => observed.installations.iter().find(|candidate| {
            candidate.id.0 == expected
                && candidate.runtime_status == AppInstallationRuntimeStatus::Runnable
        }),
        None => workbench_installation(&observed, registered.as_deref()),
    }
    .ok_or(StatusCode::FAILED_DEPENDENCY)?;
    if !installation.version.as_deref().is_some_and(codex_supports_no_daemon) {
        return Err(StatusCode::NOT_IMPLEMENTED);
    }
    let launch_paths = prepend_installation_dir(&installation.path, &codex_search_paths);

    let verified_rollout = reference
        .map(|(id, _)| {
            native_reference::find(&history_root, id, directory).map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    StatusCode::NOT_FOUND
                } else {
                    StatusCode::UNPROCESSABLE_ENTITY
                }
            })
        })
        .transpose()?;
    let authorized_project_roots = settings
        .as_ref()
        .map_or_else(|| std::slice::from_ref(&host.home), |value| value.project_roots.as_slice());
    let mut command = if let Some(path) = &verified_rollout {
        let relative_path = path
            .strip_prefix(&history_root)
            .ok()
            .and_then(Path::to_str)
            .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
        identity.source = SessionSource::File { relative_path: relative_path.to_owned() };
        let mut registry = SourceRegistry::new(
            scope.clone(),
            host.id.clone(),
            instance.instance_id,
            SessionProvider::Codex,
            vec![history_root.clone()],
        )
        .map_err(|_| StatusCode::FORBIDDEN)?;
        let session = SessionMeta {
            identity: identity.clone(),
            capabilities: SessionCapabilities {
                read: true,
                delete: false,
                resume: true,
                export_markdown: false,
            },
            title: None,
            summary: None,
            project_dir: Some(cwd.to_owned()),
            created_at: None,
            last_active_at: None,
            source_path: None,
        };
        registry
            .register(&session, path.to_owned())
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
        build_resume_plan(
            &registry,
            &identity,
            installation,
            &ResumeContext {
                execution_home: &host.home,
                search_paths: &launch_paths,
                data_dir: &history_root,
                authorized_project_roots,
                omp: None,
                pi_config_dir: None,
                xdg_state_home: None,
                xdg_cache_home: None,
            },
        )
        .and_then(|plan| {
            plan.command_with_credentials(|_, _| Err("unexpected credential handler".into()))
        })
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?
    } else {
        let request = LaunchRequest {
            app_id: AppId::Codex,
            installation_id: installation.id.clone(),
            cwd: cwd.to_owned(),
            args: Vec::new(),
            skip_permissions: false,
        };
        let material = validate_launch_request(
            &request,
            &host.id,
            &observed.installations,
            authorized_project_roots,
            false,
        )
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
        vw_agent_apps::apps::launch::host::command(material, &host.home, &launch_paths)
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?
    };
    if reference.is_none() {
        command.args(workbench_native_args(AppId::Codex));
    } else {
        command.arg("--no-alt-screen");
    }
    command.arg("--no-daemon").env("CODEX_HOME", &history_root);
    Ok(WorkbenchCodexLaunch {
        command,
        installation_id: installation.id.0.clone(),
        history_root,
        verified_rollout,
    })
}

#[cfg(target_os = "macos")]
pub fn workbench_codex_continue_recovery_command(
    scope: &vw_api_transport::ProjectScope,
    directory: &Path,
) -> Result<WorkbenchCodexLaunch, StatusCode> {
    let mut planned = workbench_codex_recovery_command(scope, directory, None)?;
    let existing: Vec<_> = planned.command.get_args().map(std::ffi::OsStr::to_os_string).collect();
    let mut rebuilt = std::process::Command::new(planned.command.get_program());
    rebuilt.env_clear();
    if let Some(cwd) = planned.command.get_current_dir() {
        rebuilt.current_dir(cwd);
    }
    rebuilt.envs(planned.command.get_envs().filter_map(|(k, v)| Some((k, v?))));
    rebuilt.args(["resume", "--last"]).args(existing);
    planned.command = rebuilt;
    Ok(planned)
}

#[cfg(target_os = "macos")]
pub struct WorkbenchAgyLaunch {
    pub command: std::process::Command,
    pub installation_id: String,
    pub history_root: PathBuf,
}

#[cfg(target_os = "macos")]
fn agy_recovery_access(
    scope: &vw_api_transport::ProjectScope,
    require_existing_history: bool,
) -> Result<(super::access::Authorization, Option<PathBuf>, PathBuf, PathBuf), StatusCode> {
    let policy = configured_policy_path();
    let authorization =
        workbench_authorization_with_policy(policy.as_deref(), scope.tenant_scope())?;
    authorize_native_login(&authorization, AppId::Agy)?;
    let root =
        authorization.host.home.canonicalize().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if root != authorization.host.home {
        return Err(StatusCode::PRECONDITION_FAILED);
    }
    let agy_root = root.join(".gemini/antigravity-cli");
    vw_agent_apps::sessions::providers::agy::checked_path(&agy_root)
        .map_err(|_| StatusCode::PRECONDITION_FAILED)?;
    if require_existing_history {
        match std::fs::symlink_metadata(&agy_root) {
            Ok(metadata) if metadata.is_dir() => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(StatusCode::NOT_FOUND);
            }
            _ => return Err(StatusCode::PRECONDITION_FAILED),
        }
    }
    Ok((authorization, policy, root, agy_root))
}

#[cfg(target_os = "macos")]
pub fn verify_agy_conversation(
    scope: &vw_api_transport::ProjectScope,
    agy_root: &Path,
    id: uuid::Uuid,
    directory: &Path,
) -> Result<(), StatusCode> {
    use vw_api_external_session::{
        ExternalSessionId, ExternalSessionIdentity, SessionProvider, SessionSource,
    };

    if id.is_nil()
        || directory.canonicalize().ok().as_deref() != Some(directory)
        || !directory.is_dir()
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    vw_agent_apps::sessions::providers::agy::checked_path(agy_root)
        .map_err(|_| StatusCode::PRECONDITION_FAILED)?;
    match std::fs::symlink_metadata(agy_root) {
        Ok(metadata) if metadata.is_dir() => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(StatusCode::NOT_FOUND);
        }
        _ => return Err(StatusCode::PRECONDITION_FAILED),
    }
    let identity = ExternalSessionIdentity {
        scope: scope.clone(),
        target_host: local_app_auth::HOST_ID.into(),
        instance_id: "default".into(),
        provider: SessionProvider::Agy,
        session_id: ExternalSessionId(id.to_string()),
        source: SessionSource::Sqlite {
            database: "conversation_summaries.db".into(),
            record_id: id.to_string(),
        },
    };
    let sessions = vw_agent_apps::sessions::providers::agy::scan_sessions(
        &[agy_root.join("brain")],
        &identity,
    )
    .map_err(|_| StatusCode::PRECONDITION_FAILED)?;
    let target_id = id.to_string();
    let session = sessions
        .into_iter()
        .find(|entry| entry.identity.session_id.0 == target_id)
        .ok_or(StatusCode::NOT_FOUND)?;
    let matches_directory = session
        .project_dir
        .as_deref()
        .map(Path::new)
        .filter(|path| path.is_absolute())
        .and_then(|path| path.canonicalize().ok())
        .is_some_and(|actual| actual == directory);
    if !matches_directory {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn workbench_supports_agy_recovery<'a>(
    scope: &vw_api_transport::ProjectScope,
    mut directories: impl Iterator<Item = &'a Path>,
) -> bool {
    let Ok((authorization, policy, root, _)) = agy_recovery_access(scope, false) else {
        return false;
    };
    if !directories.any(|directory| directory.is_absolute() && directory.starts_with(&root)) {
        return false;
    }
    let Ok((observed, registered, _)) =
        discover_for_host(&authorization.host, policy.as_deref(), AppId::Agy)
    else {
        return false;
    };
    workbench_installation(&observed, registered.as_deref()).is_some()
}

#[cfg(target_os = "macos")]
pub fn workbench_agy_recovery_command(
    scope: &vw_api_transport::ProjectScope,
    directory: &Path,
    reference: Option<(uuid::Uuid, &str)>,
    continue_latest: bool,
) -> Result<WorkbenchAgyLaunch, StatusCode> {
    use vw_api_app_identity::AppInstallationRuntimeStatus;

    if continue_latest && reference.is_some() {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (authorization, policy, root, agy_root) = agy_recovery_access(scope, reference.is_some())?;
    let cwd = directory.to_str().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    if directory.canonicalize().ok().as_deref() != Some(directory)
        || !directory.is_dir()
        || !directory.starts_with(&root)
        || cwd.chars().any(char::is_control)
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let host = &authorization.host;
    let (observed, registered, discovered_search_paths) =
        discover_for_host(host, policy.as_deref(), AppId::Agy)?;
    let installation = match reference.map(|(_, installation)| installation) {
        Some(expected) => observed.installations.iter().find(|candidate| {
            candidate.id.0 == expected
                && candidate.runtime_status == AppInstallationRuntimeStatus::Runnable
        }),
        None => workbench_installation(&observed, registered.as_deref()),
    }
    .ok_or(StatusCode::FAILED_DEPENDENCY)?;
    if let Some((id, _)) = reference {
        verify_agy_conversation(scope, &agy_root, id, directory)?;
    }
    let request = LaunchRequest {
        app_id: AppId::Agy,
        installation_id: installation.id.clone(),
        cwd: cwd.to_owned(),
        args: Vec::new(),
        skip_permissions: false,
    };
    let mut material = validate_launch_request(
        &request,
        &host.id,
        &observed.installations,
        std::slice::from_ref(&root),
        false,
    )
    .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    material.args.extend(workbench_native_args(AppId::Agy).iter().copied().map(str::to_owned));
    if let Some((id, _)) = reference {
        material.args.push(format!("--conversation={id}"));
    } else if continue_latest {
        material.args.push("--continue".into());
    }
    let launch_paths = prepend_installation_dir(&installation.path, &discovered_search_paths);
    let mut command = vw_agent_apps::apps::launch::host::command(material, &root, &launch_paths)
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    command.envs(workbench_native_env(AppId::Agy).iter().copied());
    if !["LANG", "LC_ALL", "LC_CTYPE"]
        .into_iter()
        .any(|key| std::env::var_os(key).is_some_and(|value| !value.is_empty()))
    {
        command.env("LC_CTYPE", "en_US.UTF-8");
    }
    Ok(WorkbenchAgyLaunch {
        command,
        installation_id: installation.id.0.clone(),
        history_root: agy_root,
    })
}

pub const RECOVERABLE_EXTRA_NATIVE_CLIS: &[&str] =
    &["claude", "gemini", "opencode", "grokbuild", "kimi", "pi"];

#[cfg(target_os = "macos")]
pub struct WorkbenchNativeCliLaunch {
    pub command: std::process::Command,
    pub installation_id: String,
    pub history_root: PathBuf,
    pub bound_session_id: Option<String>,
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExtraNativeRecoveryApp {
    Claude,
    Gemini,
    OpenCode,
    GrokBuild,
    Kimi,
    Pi,
}

#[cfg(target_os = "macos")]
impl ExtraNativeRecoveryApp {
    fn parse(key: &str) -> Option<Self> {
        match key {
            "claude" => Some(Self::Claude),
            "gemini" => Some(Self::Gemini),
            "opencode" => Some(Self::OpenCode),
            "grokbuild" => Some(Self::GrokBuild),
            "kimi" => Some(Self::Kimi),
            "pi" => Some(Self::Pi),
            _ => None,
        }
    }

    fn app_id(self) -> AppId {
        match self {
            Self::Claude => AppId::Claude,
            Self::Gemini => AppId::Gemini,
            Self::OpenCode => AppId::OpenCode,
            Self::GrokBuild => AppId::GrokBuild,
            Self::Kimi => AppId::Kimi,
            Self::Pi => AppId::Pi,
        }
    }

    fn provider(self) -> vw_api_external_session::SessionProvider {
        use vw_api_external_session::SessionProvider as P;
        match self {
            Self::Claude => P::Claude,
            Self::Gemini => P::Gemini,
            Self::OpenCode => P::Opencode,
            Self::GrokBuild => P::Grokbuild,
            Self::Kimi => P::Kimi,
            Self::Pi => P::Pi,
        }
    }

    fn history_root(self, home: &Path) -> PathBuf {
        match self {
            Self::Claude => home.join(".claude"),
            Self::Gemini => home.join(".gemini"),
            Self::OpenCode => home.join(".local/share/opencode"),
            Self::GrokBuild => home.join(".grok"),
            Self::Kimi => home.join(".kimi"),
            Self::Pi => home.join(".pi/agent"),
        }
    }

    fn uses_runtime_lock(self) -> bool {
        matches!(self, Self::Kimi)
    }

    fn allocate_session_id(self) -> Result<String, StatusCode> {
        match self {
            Self::OpenCode => ordered_id::descending(ordered_id::Prefix::Session, None)
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE),
            Self::Claude | Self::Gemini | Self::GrokBuild | Self::Pi => {
                Ok(uuid::Uuid::new_v4().to_string())
            }
            Self::Kimi => Err(StatusCode::UNPROCESSABLE_ENTITY),
        }
    }

    fn valid_session_id(self, id: &str) -> bool {
        if id.is_empty()
            || id.len() > 256
            || id.starts_with('-')
            || id == "."
            || id == ".."
            || id.chars().any(|c| c.is_control() || matches!(c, '/' | '\\'))
        {
            return false;
        }
        match self {
            Self::Claude | Self::Gemini | Self::GrokBuild | Self::Pi => {
                uuid::Uuid::parse_str(id).is_ok_and(|u| !u.is_nil())
                    || id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            }
            Self::OpenCode => {
                id.starts_with("ses_")
                    && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            }
            Self::Kimi => id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        }
    }

    fn append_session_args(self, args: &mut Vec<String>, id: &str, exists_on_disk: bool) {
        match self {
            Self::Claude | Self::Gemini | Self::GrokBuild => {
                let flag = if exists_on_disk { "--resume" } else { "--session-id" };
                args.extend([flag.into(), id.to_owned()]);
            }
            Self::OpenCode => {
                args.extend(["--session".into(), id.to_owned()]);
            }
            Self::Pi => {
                args.extend(["--session-id".into(), id.to_owned()]);
            }
            Self::Kimi => {
                args.extend(["--session".into(), id.to_owned()]);
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn ensure_no_symlink_ancestors(path: &Path) -> Result<(), StatusCode> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::CurDir))
    {
        return Err(StatusCode::PRECONDITION_FAILED);
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component);
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(StatusCode::PRECONDITION_FAILED);
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(_) => return Err(StatusCode::PRECONDITION_FAILED),
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn scan_extra_native_sessions(
    scope: &vw_api_transport::ProjectScope,
    app: ExtraNativeRecoveryApp,
    home: &Path,
    history_root: &Path,
    directory: &Path,
) -> Result<Vec<vw_api_external_session::SessionMeta>, StatusCode> {
    use vw_agent_apps::sessions::providers as p;
    use vw_api_external_session::{ExternalSessionId, ExternalSessionIdentity, SessionSource};

    ensure_no_symlink_ancestors(history_root)?;
    match std::fs::symlink_metadata(history_root) {
        Ok(meta) if meta.is_dir() => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        _ => return Err(StatusCode::PRECONDITION_FAILED),
    }
    let identity = ExternalSessionIdentity {
        scope: scope.clone(),
        target_host: local_app_auth::HOST_ID.into(),
        instance_id: "default".into(),
        provider: app.provider(),
        session_id: ExternalSessionId("scan".into()),
        source: SessionSource::File { relative_path: String::new() },
    };
    let sessions = match app {
        ExtraNativeRecoveryApp::Claude => p::claude::scan_sessions(history_root, &identity)
            .map_err(|_| StatusCode::PRECONDITION_FAILED)?,
        ExtraNativeRecoveryApp::Gemini => p::gemini::scan_sessions(history_root, &identity)
            .map_err(|_| StatusCode::PRECONDITION_FAILED)?,
        ExtraNativeRecoveryApp::OpenCode => {
            p::opencode_sqlite::scan_sessions(history_root, &identity)
                .map_err(|_| StatusCode::PRECONDITION_FAILED)?
        }
        ExtraNativeRecoveryApp::GrokBuild => p::grokbuild::scan_sessions(history_root, &identity)
            .map_err(|_| StatusCode::PRECONDITION_FAILED)?,
        ExtraNativeRecoveryApp::Kimi => p::kimi::scan_sessions(history_root, &identity)
            .map_err(|_| StatusCode::PRECONDITION_FAILED)?,
        ExtraNativeRecoveryApp::Pi => p::pi::scan_sessions(
            &p::pi::PiSessionContext {
                home,
                configured_agent_dir: Some(history_root),
                env_agent_dir: None,
                env_session_dir: None,
                project_dir: Some(directory),
            },
            &identity,
        )
        .map_err(|_| StatusCode::PRECONDITION_FAILED)?,
    };
    Ok(sessions)
}

#[cfg(target_os = "macos")]
fn session_matches_directory(
    session: &vw_api_external_session::SessionMeta,
    directory: &Path,
) -> bool {
    session
        .project_dir
        .as_deref()
        .map(Path::new)
        .filter(|path| path.is_absolute())
        .and_then(|path| path.canonicalize().ok())
        .is_some_and(|actual| actual == directory)
}

#[cfg(target_os = "macos")]
pub fn verify_kimi_session(
    scope: &vw_api_transport::ProjectScope,
    kimi_root: &Path,
    id: &str,
    directory: &Path,
) -> Result<(), StatusCode> {
    if !ExtraNativeRecoveryApp::Kimi.valid_session_id(id)
        || directory.canonicalize().ok().as_deref() != Some(directory)
        || !directory.is_dir()
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let home = kimi_root.parent().ok_or(StatusCode::PRECONDITION_FAILED)?;
    let sessions = scan_extra_native_sessions(
        scope,
        ExtraNativeRecoveryApp::Kimi,
        home,
        kimi_root,
        directory,
    )?;
    let found = sessions
        .into_iter()
        .find(|entry| entry.identity.session_id.0 == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    if !session_matches_directory(&found, directory) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn workbench_supports_extra_native_recovery<'a>(
    scope: &vw_api_transport::ProjectScope,
    app_key: &str,
    mut directories: impl Iterator<Item = &'a Path>,
) -> bool {
    let Some(app) = ExtraNativeRecoveryApp::parse(app_key) else {
        return false;
    };
    let policy = configured_policy_path();
    let Ok(authorization) =
        workbench_authorization_with_policy(policy.as_deref(), scope.tenant_scope())
    else {
        return false;
    };
    if authorize_native_login(&authorization, app.app_id()).is_err() {
        return false;
    }
    let Ok(root) = authorization.host.home.canonicalize() else {
        return false;
    };
    if root != authorization.host.home {
        return false;
    }
    if ensure_no_symlink_ancestors(&app.history_root(&root)).is_err() {
        return false;
    }
    if !directories.any(|directory| directory.is_absolute() && directory.starts_with(&root)) {
        return false;
    }
    let Ok((observed, registered, _)) =
        discover_for_host(&authorization.host, policy.as_deref(), app.app_id())
    else {
        return false;
    };
    workbench_installation(&observed, registered.as_deref()).is_some()
}

#[cfg(target_os = "macos")]
pub fn workbench_extra_native_recovery_command(
    scope: &vw_api_transport::ProjectScope,
    app_key: &str,
    directory: &Path,
    reference: Option<(&str, &str)>,
    continue_latest: bool,
    excluded_ids: &std::collections::HashSet<String>,
) -> Result<WorkbenchNativeCliLaunch, StatusCode> {
    use vw_api_app_identity::AppInstallationRuntimeStatus;

    let app = ExtraNativeRecoveryApp::parse(app_key).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    if continue_latest && reference.is_some() {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let policy = configured_policy_path();
    let authorization =
        workbench_authorization_with_policy(policy.as_deref(), scope.tenant_scope())?;
    authorize_native_login(&authorization, app.app_id())?;
    let root =
        authorization.host.home.canonicalize().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if root != authorization.host.home {
        return Err(StatusCode::PRECONDITION_FAILED);
    }
    let history_root = app.history_root(&root);
    ensure_no_symlink_ancestors(&history_root)?;
    let cwd = directory.to_str().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    if directory.canonicalize().ok().as_deref() != Some(directory)
        || !directory.is_dir()
        || !directory.starts_with(&root)
        || cwd.chars().any(char::is_control)
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let host = &authorization.host;
    let (observed, registered, discovered_search_paths) =
        discover_for_host(host, policy.as_deref(), app.app_id())?;
    let installation = match reference.map(|(_, inst)| inst) {
        Some(expected) => observed.installations.iter().find(|candidate| {
            candidate.id.0 == expected
                && candidate.runtime_status == AppInstallationRuntimeStatus::Runnable
        }),
        None => workbench_installation(&observed, registered.as_deref()),
    }
    .ok_or(StatusCode::FAILED_DEPENDENCY)?;

    let mut extra_args = Vec::new();
    let bound_session_id = if let Some((id, _)) = reference {
        if !app.valid_session_id(id) {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let sessions = scan_extra_native_sessions(scope, app, &root, &history_root, directory)?;
        let existing = sessions.into_iter().find(|entry| entry.identity.session_id.0 == id);
        match existing {
            Some(found) => {
                if !session_matches_directory(&found, directory) {
                    return Err(StatusCode::UNPROCESSABLE_ENTITY);
                }
                app.append_session_args(&mut extra_args, id, true);
            }
            None if app.uses_runtime_lock() => {
                return Err(StatusCode::NOT_FOUND);
            }
            None => {
                app.append_session_args(&mut extra_args, id, false);
            }
        }
        Some(id.to_owned())
    } else if app.uses_runtime_lock() {
        if continue_latest {
            WorkbenchContinue::for_app(app.app_id())
                .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?
                .append(&mut extra_args);
        }
        None
    } else if continue_latest {
        let mut candidates: Vec<_> =
            scan_extra_native_sessions(scope, app, &root, &history_root, directory)?
                .into_iter()
                .filter(|entry| {
                    app.valid_session_id(&entry.identity.session_id.0)
                        && !excluded_ids.contains(&entry.identity.session_id.0)
                        && session_matches_directory(entry, directory)
                })
                .collect();
        candidates.sort_by(|a, b| {
            b.last_active_at
                .cmp(&a.last_active_at)
                .then_with(|| b.created_at.cmp(&a.created_at))
                .then_with(|| a.identity.session_id.0.cmp(&b.identity.session_id.0))
        });
        if let Some(chosen) = candidates.into_iter().next() {
            let id = chosen.identity.session_id.0;
            app.append_session_args(&mut extra_args, &id, true);
            Some(id)
        } else {
            let id = app.allocate_session_id()?;
            app.append_session_args(&mut extra_args, &id, false);
            Some(id)
        }
    } else {
        let id = app.allocate_session_id()?;
        app.append_session_args(&mut extra_args, &id, false);
        Some(id)
    };

    let request = LaunchRequest {
        app_id: app.app_id(),
        installation_id: installation.id.clone(),
        cwd: cwd.to_owned(),
        args: Vec::new(),
        skip_permissions: false,
    };
    let mut material = validate_launch_request(
        &request,
        &host.id,
        &observed.installations,
        std::slice::from_ref(&root),
        false,
    )
    .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    material.args.extend(workbench_native_args(app.app_id()).iter().copied().map(str::to_owned));
    material.args.extend(extra_args);
    let launch_paths = prepend_installation_dir(&installation.path, &discovered_search_paths);
    let mut command = vw_agent_apps::apps::launch::host::command(material, &root, &launch_paths)
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    command.envs(workbench_native_env(app.app_id()).iter().copied());
    if !["LANG", "LC_ALL", "LC_CTYPE"]
        .into_iter()
        .any(|key| std::env::var_os(key).is_some_and(|value| !value.is_empty()))
    {
        command.env("LC_CTYPE", "en_US.UTF-8");
    }
    Ok(WorkbenchNativeCliLaunch {
        command,
        installation_id: installation.id.0.clone(),
        history_root,
        bound_session_id,
    })
}
