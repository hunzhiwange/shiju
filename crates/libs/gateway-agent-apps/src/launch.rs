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
            Self::Hermes => args.extend(["chat".into(), "--tui".into(), format!("--query={prompt}")]),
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
fn discover_installations(
    app_id: vw_api_app_identity::AppId,
    host_id: &str,
    home: &Path,
    search_paths: &[PathBuf],
    applications: PathBuf,
) -> Result<vw_api_app_identity::AppInstallationReport, StatusCode> {
    use vw_agent_apps::apps::{
        discovery::read::{LocalReadEnvironment, native_cli_entry, read, read_native_cli},
        lifecycle::native_cli::{HostPlatform, registered},
    };

    if !app_id.is_workbench_catalog_cli() {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let env = LocalReadEnvironment {
        host_id: host_id.to_owned(),
        home: home.to_owned(),
        search_paths: search_paths.to_vec(),
        applications,
    };
    if app_id.is_standard_catalog_app() {
        return read(app_id, &env).map_err(|_| StatusCode::SERVICE_UNAVAILABLE);
    }
    let mut entry = native_cli_entry(app_id).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let recipe = HostPlatform::current()
        .and_then(|platform| registered(app_id, platform))
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    entry.cli_command = Some(recipe.executable.into());
    read_native_cli(&entry, &env, search_paths, true).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

#[cfg(target_os = "macos")]
fn workbench_authorization(tenant: &TenantScope) -> Result<super::access::Authorization, StatusCode> {
    let policy = std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(PathBuf::from);
    let authorization = super::access::authorize_identity_launch(
        policy.as_deref(), &HeaderMap::new(), tenant, local_app_auth::HOST_ID,
    )?;
    if authorization.host.id != local_app_auth::HOST_ID {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(authorization)
}

#[cfg(target_os = "macos")]
fn workbench_installation(
    observed: &vw_api_app_identity::AppInstallationReport,
) -> Option<&vw_api_app_identity::AppInstallation> {
    use vw_api_app_identity::AppInstallationRuntimeStatus;

    let mut runnable = observed.installations.iter().filter(|installation| {
        installation.runtime_status == AppInstallationRuntimeStatus::Runnable
    });
    let first = runnable.next()?;
    if first.is_path_default { Some(first) } else {
        Some(runnable.find(|candidate| candidate.is_path_default).unwrap_or(first))
    }
}

#[cfg(target_os = "macos")]
pub(super) fn workbench_selection(
    tenant: &TenantScope,
    app: AppId,
) -> Option<vw_api_app_identity::AppInstallationId> {
    let authorization = workbench_authorization(tenant).ok()?;
    authorize_native_login(&authorization, app).ok()?;
    let host = &authorization.host;
    let observed = discover_installations(
        app, &host.id, &host.home, &host.native_cli_search_paths(app), host.applications.clone(),
    ).ok()?;
    workbench_installation(&observed).map(|installation| installation.id.clone())
}

#[cfg(target_os = "macos")]
fn workbench_shiju(search_paths: &[PathBuf]) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    std::env::current_exe().ok().map(|exe| exe.with_file_name("shiju"))
        .into_iter()
        .chain(search_paths.iter().map(|dir| dir.join("shiju")))
        .find(|path| path.is_absolute() && path.metadata().is_ok_and(|meta| {
            meta.is_file() && meta.permissions().mode() & 0o111 != 0
        }))
}

#[cfg(target_os = "macos")]
pub fn workbench_native_apps(tenant: &TenantScope) -> Vec<vw_api_types::cli_workbench::CliWorkbenchNativeApp> {
    use vw_api_app_identity::AppRuntimeKind;
    use vw_api_types::cli_workbench::CliWorkbenchNativeApp;

    let Ok(authorization) = workbench_authorization(tenant) else { return Vec::new() };
    let host = &authorization.host;
    let shiju = workbench_shiju(&host.search_paths).map(|_| CliWorkbenchNativeApp {
        id: vw_api_types::cli_workbench::SHIJU_CLI_APP_ID.into(),
        name: "ShiJu CLI".into(),
        supports_initial_prompt: false,
    });
    let apps = vw_agent_apps::apps::acp_projection::catalog_with_acp().into_iter().filter_map(|app| {
        let entry = app.metadata;
        if !entry.id.is_workbench_catalog_cli()
            || !entry.runtime_kinds.contains(&AppRuntimeKind::NativeCli)
            || authorize_native_login(&authorization, entry.id).is_err()
        {
            return None;
        }
        let observed = discover_installations(
            entry.id, &host.id, &host.home, &host.native_cli_search_paths(entry.id), host.applications.clone(),
        ).ok()?;
        workbench_installation(&observed)?;
        let serde_json::Value::String(id) = serde_json::to_value(entry.id).ok()? else { return None };
        Some(CliWorkbenchNativeApp {
            id,
            name: entry.name,
            supports_initial_prompt: WorkbenchInitialPrompt::for_app(entry.id).is_some(),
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
    workbench_command_inner(tenant, target, directory, None, initial_prompt)
}

#[cfg(target_os = "macos")]
pub fn workbench_managed_codex_command(
    tenant: &TenantScope,
    target: &vw_api_types::cli_workbench::CliWorkbenchTarget,
    directory: &str,
    executable: PathBuf,
) -> Result<std::process::Command, StatusCode> {
    workbench_command_inner(tenant, target, directory, Some(executable), None)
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
) -> Result<std::process::Command, StatusCode> {
    use vw_api_types::cli_workbench::CliWorkbenchTarget;

    let authorization = workbench_authorization(tenant)?;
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
        CliWorkbenchTarget::Shell => (
            LaunchMaterial {
                program: PathBuf::from("/bin/zsh"),
                cwd,
                args: vec!["-i".into()],
                skip_permissions: false,
            },
            &[],
        ),
        CliWorkbenchTarget::NativeCli { app_id } if app_id == vw_api_types::cli_workbench::SHIJU_CLI_APP_ID => {
            if initial_prompt.is_some() {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
            (LaunchMaterial {
                program: workbench_shiju(&search_paths).ok_or(StatusCode::SERVICE_UNAVAILABLE)?,
                cwd,
                args: vec!["agent".into()],
                skip_permissions: false,
            }, &[])
        }
        CliWorkbenchTarget::NativeCli { app_id } => {
            let app_id = workbench_catalog_cli(app_id)?;
            authorize_native_login(&authorization, app_id)?;
            search_paths = std::borrow::Cow::Owned(host.native_cli_search_paths(app_id));
            let observed = discover_installations(
                app_id, &host.id, &host.home, &search_paths, host.applications.clone(),
            )?;
            let installation = workbench_installation(&observed).ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
            let request = LaunchRequest {
                app_id,
                installation_id: installation.id.clone(),
                cwd: directory.to_owned(),
                args: Vec::new(),
                skip_permissions: false,
            };
            let mut material = validate_launch_request(
                &request, &host.id, &observed.installations, std::slice::from_ref(&root), false,
            ).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
            material.args.extend(workbench_native_args(app_id).iter().copied().map(str::to_owned));
            if app_id == AppId::Codex && installation.version.as_deref().is_some_and(codex_supports_no_daemon) {
                material.args.push("--no-daemon".into());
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
    if !["LANG", "LC_ALL", "LC_CTYPE"].into_iter()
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
) -> Result<(
    super::access::ExternalResumeHost,
    super::access::ExternalHistoryInstance,
    vw_api_external_session::ExternalSessionIdentity,
), StatusCode> {
    use vw_api_app_identity::AppId;
    use vw_api_external_session::{ExternalSessionId, ExternalSessionIdentity, SessionProvider, SessionSource};

    let authorization = workbench_authorization(scope.tenant_scope())?;
    authorize_native_login(&authorization, AppId::Codex)?;
    let policy = std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(PathBuf::from);
    let identity = ExternalSessionIdentity {
        scope: scope.clone(),
        target_host: authorization.host.id.clone(),
        instance_id: "default".into(),
        provider: SessionProvider::Codex,
        session_id: ExternalSessionId(reference.map(|id| id.to_string()).unwrap_or_default()),
        source: SessionSource::File { relative_path: String::new() },
    };
    let (host, instance, _, _) = super::access::authorize_external_history_resume(
        policy.as_deref(), &HeaderMap::new(), &identity, false,
    )?;
    let default_history = host.home.join(".codex");
    match std::fs::symlink_metadata(&default_history) {
        Ok(metadata) if metadata.is_dir() => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && reference.is_some() => {
            return Err(StatusCode::NOT_FOUND);
        }
        _ => return Err(StatusCode::PRECONDITION_FAILED),
    }
    if instance.root != default_history || instance.root.canonicalize().ok().as_ref() != Some(&instance.root) {
        return Err(StatusCode::PRECONDITION_FAILED);
    }
    Ok((host, instance, identity))
}

#[cfg(target_os = "macos")]
pub fn workbench_supports_codex_recovery<'a>(
    scope: &vw_api_transport::ProjectScope,
    mut directories: impl Iterator<Item = &'a Path>,
) -> bool {
    use vw_agent_apps::apps::discovery::read::{LocalReadEnvironment, locate_cli, resolve_cli_installation};
    use vw_api_app_identity::AppId;

    let Ok((host, instance, _)) = codex_recovery_access(scope, None) else { return false };
    let roots = instance.resume.as_ref().map_or_else(
        || std::slice::from_ref(&host.home),
        |settings| settings.project_roots.as_slice(),
    );
    if !directories.any(|directory| {
        directory.starts_with(&host.home) && roots.iter().any(|root| {
            root.is_absolute() && root.canonicalize().is_ok_and(|root| root.is_dir() && directory.starts_with(root))
        })
    }) {
        return false;
    }
    let environment = LocalReadEnvironment {
        host_id: host.id,
        home: host.home,
        search_paths: host.search_paths,
        applications: host.applications,
    };
    match instance.resume {
        Some(settings) => resolve_cli_installation(AppId::Codex, &environment, &settings.installation_id).unwrap_or(false),
        None => locate_cli(AppId::Codex, &environment).is_ok(),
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
    use vw_api_external_session::{SessionCapabilities, SessionMeta, SessionProvider, SessionSource};

    let (host, instance, mut identity) = codex_recovery_access(scope, reference.map(|(id, _)| id))?;
    let cwd = directory.to_str().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    if directory.canonicalize().ok().as_deref() != Some(directory)
        || !directory.is_dir()
        || !directory.starts_with(&host.home)
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let settings = instance.resume;
    let history_root = instance.root;
    let required_installation = settings.as_ref().map(|settings| settings.installation_id.0.as_str());
    let expected_installation = reference.map(|(_, installation)| installation);
    if let (Some(required), Some(expected)) = (required_installation, expected_installation)
        && required != expected
    {
        return Err(StatusCode::FORBIDDEN);
    }

    let observed = discover_installations(
        AppId::Codex,
        &host.id,
        &host.home,
        &host.search_paths,
        host.applications.clone(),
    )?;
    let installation = match expected_installation.or(required_installation) {
        Some(expected) => observed.installations.iter().find(|candidate| {
            candidate.id.0 == expected
                && candidate.runtime_status == AppInstallationRuntimeStatus::Runnable
        }),
        None => workbench_installation(&observed),
    }
    .ok_or(StatusCode::FAILED_DEPENDENCY)?;
    if !installation.version.as_deref().is_some_and(codex_supports_no_daemon) {
        return Err(StatusCode::NOT_IMPLEMENTED);
    }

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
    let authorized_project_roots = settings.as_ref().map_or_else(
        || std::slice::from_ref(&host.home),
        |value| value.project_roots.as_slice(),
    );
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
                search_paths: &host.search_paths,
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
        vw_agent_apps::apps::launch::host::command(material, &host.home, &host.search_paths)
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
