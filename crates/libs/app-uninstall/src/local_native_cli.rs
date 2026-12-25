use super::{HostExecutionEnvironment, LocalReadEnvironment, validate_environments};
use app_discovery::{
    native_cli::parse_version,
    read,
    registry::{NativeCliRegistry, RegistryError},
    version,
};
use app_lifecycle::{
    manual_commands::{self, ManualAction, ManualMethod, ManualPlatform},
    native_cli::{self, HostPlatform, InstallEnvironment},
    npm, update,
};
use app_versions::latest::UnknownReason;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};
use vw_api_app_identity::{
    AppCatalogEntry, AppId, AppInstallation, AppInstallationEnvironment, AppInstallationId,
    AppInstallationReport, AppInstallationRuntimeStatus, AppInstallationSource,
};
use vw_api_app_operations::{
    AppLifecycleAction, NativeCliManualGuidance, NativeCliStatus, NativeCliVersionMode,
};

#[path = "local_native_cli_employee.rs"]
pub(super) mod employee;

pub(super) fn entry(app: AppId) -> Result<AppCatalogEntry, String> {
    let command = native_cli::executable(app).ok_or("unknown native CLI application")?;
    let mut entry = read::native_cli_entry(app).unwrap_or_else(|| AppCatalogEntry {
        id: app,
        name: match app {
            AppId::Mcode => "MiniMax Code".into(),
            AppId::Dsh => "DeepSeek CLI".into(),
            _ => command.into(),
        },
        cli_command: Some(command.into()),
        runtime_kinds: Vec::new(),
    });
    entry.cli_command = Some(command.into());
    Ok(entry)
}

pub async fn native_cli_releases(
    client: &reqwest::Client,
    app: AppId,
) -> Result<Vec<String>, UnknownReason> {
    let _platform = HostPlatform::current().ok_or(UnknownReason::Unsupported)?;
    if app == AppId::ShiJu {
        return employee::releases(client, employee::OFFICIAL_RELEASE_API).await;
    }
    Err(UnknownReason::Unsupported)
}

pub(super) fn probe_adapter(
    app: AppId,
    path: &Path,
    search_path: &std::ffi::OsStr,
) -> std::io::Result<version::VersionProbe> {
    version::probe_acp_initialize(path, search_path, |output| {
        let reply: serde_json::Value = serde_json::from_str(output).ok()?;
        let result = reply.get("result")?;
        if reply["jsonrpc"] != "2.0"
            || reply["id"] != 1
            || reply.get("error").is_some()
            || result["protocolVersion"] != 1
        {
            return None;
        }
        let info = result.get("agentInfo")?;
        let name = info["name"].as_str()?;
        let reported = info["version"].as_str()?;
        let matched = match app {
            AppId::GlmAgent => name == "glm-acp-agent",
            AppId::CorustAgent => {
                matches!(name, "corust-acp" | "corust-agent" | "corust-agent-acp")
            }
            _ => false,
        };
        matched.then(|| parse_version(reported)).flatten()
    })
}

pub(super) fn accepts_native_entry(app: AppId, path: &Path) -> bool {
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

fn build_probe_paths(env: &LocalReadEnvironment, registered: Option<&Path>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut push = |dir: PathBuf| {
        if dir.is_absolute() && !paths.contains(&dir) {
            paths.push(dir);
        }
    };
    if let Some(parent) = registered.and_then(Path::parent) {
        push(parent.to_path_buf());
    }
    for dir in &env.search_paths {
        push(dir.clone());
    }
    for base in ["/usr/bin", "/bin"] {
        push(PathBuf::from(base));
    }
    paths
}

fn observed_registered(
    entry: &AppCatalogEntry,
    env: &LocalReadEnvironment,
    shell_paths: &[PathBuf],
    registered: Option<&Path>,
    include_applications: bool,
) -> Result<Vec<AppInstallation>, String> {
    let probe_paths = build_probe_paths(env, registered);
    let result = if matches!(entry.id, AppId::GlmAgent | AppId::CorustAgent) {
        let search_path = read::native_cli_probe_path(entry.id, &probe_paths)
            .map_err(|_| "invalid probe PATH")?;
        let app = entry.id;
        read::read_native_cli_registered_with_probe(
            entry,
            env,
            shell_paths,
            registered,
            include_applications,
            |path| accepts_native_entry(app, path),
            |path| probe_adapter(app, path, &search_path),
        )
    } else {
        let app = entry.id;
        read::read_native_cli_registered_where(
            entry,
            env,
            shell_paths,
            registered,
            &probe_paths,
            include_applications,
            |path| accepts_native_entry(app, path),
        )
    };
    let mut installations = result
        .map(|report| report.installations)
        .map_err(|_| "native CLI discovery unavailable".to_owned())?;
    promote_verified_npm_sources(&mut installations);
    Ok(installations)
}

fn active_registered_candidate(
    registry: &NativeCliRegistry,
    host_id: &str,
    app: AppId,
    command: &str,
) -> Result<Option<PathBuf>, String> {
    let stored = match registry.get(host_id, app) {
        Ok(Some(path)) => path,
        Ok(None) => return Ok(None),
        Err(RegistryError::CommandMismatch | RegistryError::ManagedAcpRuntime) => {
            let _ = registry.remove(host_id, app);
            return Ok(None);
        }
        Err(err) => return Err(err.to_string()),
    };
    match NativeCliRegistry::resolve_candidate_executable(&stored, command) {
        Ok(resolved) if accepts_native_entry(app, &resolved) => Ok(Some(resolved)),
        _ => {
            let _ = registry.remove(host_id, app);
            Ok(None)
        }
    }
}

pub(super) fn discover_report(
    app: AppId,
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
) -> Result<AppInstallationReport, String> {
    let entry = entry(app)?;
    let command = entry.cli_command.as_deref().ok_or("native CLI executable unavailable")?;
    let registry = NativeCliRegistry::new(&exec.registry_path);
    let active = active_registered_candidate(&registry, &env.host_id, app, command)?;
    let installations =
        observed_registered(&entry, env, &exec.shell_paths, active.as_deref(), true)?;
    Ok(AppInstallationReport { installations })
}

pub(super) fn postflight_read_environment(env: &LocalReadEnvironment) -> LocalReadEnvironment {
    let mut search_paths = env.search_paths.clone();
    for relative in [
        ".local/bin",
        ".npm-global/bin",
        ".cargo/bin",
        ".bun/bin",
        "bin",
        ".opencode/bin",
        ".kimi-code/bin",
        ".kimi/bin",
        ".grok/bin",
        ".minimax-code/bin",
        ".hermes/bin",
        ".trae-cli/bin",
        ".cursor/bin",
        ".volta/bin",
        ".local/share/pnpm",
        "Library/pnpm",
    ] {
        if search_paths.len() >= 64 {
            break;
        }
        let candidate = env.home.join(relative);
        if candidate.is_dir() && !search_paths.contains(&candidate) {
            search_paths.push(candidate);
        }
    }
    LocalReadEnvironment {
        host_id: env.host_id.clone(),
        home: env.home.clone(),
        search_paths,
        applications: env.applications.clone(),
    }
}

fn find_matching_installation<'a>(
    installations: &'a [AppInstallation],
    candidate: &Path,
) -> Option<&'a AppInstallation> {
    let candidate_str = candidate.to_string_lossy();
    let candidate_real = candidate.canonicalize().ok().map(|p| p.to_string_lossy().into_owned());
    installations.iter().find(|inst| {
        inst.path == candidate_str.as_ref()
            || (candidate_real.is_some() && inst.real_path.as_deref() == candidate_real.as_deref())
    })
}

pub fn native_cli_status(
    app: AppId,
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
) -> Result<NativeCliStatus, String> {
    validate_environments(env, exec)?;
    let entry = entry(app)?;
    if app == AppId::ShiJu {
        return employee::status(entry, env, acp_agent_registry::employee_acp_executable());
    }
    let command = entry.cli_command.as_deref().ok_or("native CLI executable unavailable")?;
    let registry = NativeCliRegistry::new(&exec.registry_path);
    let active = active_registered_candidate(&registry, &env.host_id, app, command)?;
    let installations =
        observed_registered(&entry, env, &exec.shell_paths, active.as_deref(), true)?;

    let mut registered_path = None;
    let mut registered_installation = None;
    if let Some(candidate) = active.as_ref() {
        if let Some(matched) = find_matching_installation(&installations, candidate)
            .filter(|inst| inst.runtime_status == AppInstallationRuntimeStatus::Runnable)
        {
            registered_path = Some(matched.path.clone());
            registered_installation = Some(matched.id.clone());
        } else {
            let _ = registry.remove(&env.host_id, app);
        }
    }
    if registered_installation.is_none()
        && let Some(preferred) = installations
            .iter()
            .find(|inst| inst.runtime_status == AppInstallationRuntimeStatus::Runnable)
    {
        registry.set(&env.host_id, app, Path::new(&preferred.path)).map_err(|e| e.to_string())?;
        registered_path = Some(preferred.path.clone());
        registered_installation = Some(preferred.id.clone());
    }

    Ok(build_status(entry, env, exec, installations, registered_path, registered_installation))
}

pub fn register_native_cli(
    app: AppId,
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
    path: Option<&str>,
) -> Result<NativeCliStatus, String> {
    validate_environments(env, exec)?;
    if app == AppId::ShiJu {
        return Err(employee::OFFICIAL_UPDATER_REQUIRED.into());
    }
    let entry = entry(app)?;
    let command = entry.cli_command.as_deref().ok_or("native CLI executable unavailable")?;
    let registry = NativeCliRegistry::new(&exec.registry_path);
    let Some(raw) = path.map(str::trim).filter(|s| !s.is_empty()) else {
        registry.remove(&env.host_id, app).map_err(|e| e.to_string())?;
        return native_cli_status(app, env, exec);
    };

    let candidate = NativeCliRegistry::resolve_candidate_executable(Path::new(raw), command)
        .map_err(|e| e.to_string())?;
    if !accepts_native_entry(app, &candidate) {
        return Err("managed runtime shim cannot be registered".into());
    }
    let installations =
        observed_registered(&entry, env, &exec.shell_paths, Some(&candidate), true)?;
    let matched = find_matching_installation(&installations, &candidate)
        .filter(|inst| inst.runtime_status == AppInstallationRuntimeStatus::Runnable)
        .ok_or("target CLI executable failed version probe")?;
    let reg_path = matched.path.clone();
    let reg_id = matched.id.clone();
    registry.set(&env.host_id, app, &candidate).map_err(|e| e.to_string())?;
    Ok(build_status(entry, env, exec, installations, Some(reg_path), Some(reg_id)))
}

fn build_status(
    entry: AppCatalogEntry,
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
    installations: Vec<AppInstallation>,
    registered_path: Option<String>,
    registered_installation: Option<AppInstallationId>,
) -> NativeCliStatus {
    let app = entry.id;
    let install_recipe = native_cli::official_install_command(app, InstallEnvironment::Posix);
    let install_tool_ready = install_recipe
        .as_ref()
        .is_some_and(|recipe| resolve_install_program(recipe.program, env).is_ok());

    let companions = collect_companions(env, &installations);
    let report = AppInstallationReport { installations: installations.clone() };
    let target_installation = registered_installation
        .as_ref()
        .and_then(|id| {
            installations.iter().find(|inst| {
                &inst.id == id && inst.runtime_status == AppInstallationRuntimeStatus::Runnable
            })
        })
        .or_else(|| {
            installations
                .iter()
                .find(|inst| inst.runtime_status == AppInstallationRuntimeStatus::Runnable)
        });
    let target_update = target_installation.and_then(|target| {
        (target.source != AppInstallationSource::Unknown)
            .then(|| update::plan(&report, &target.id, &companions).ok())
            .flatten()
    });

    let can_install = installations.is_empty() && exec.may_install && install_tool_ready;
    let (can_update, managed_installation) = match (target_installation, target_update.is_some()) {
        (Some(target), true) if exec.may_update => (true, Some(target.id.clone())),
        _ => (false, None),
    };
    let version_mode = if install_recipe.is_some() || target_update.is_some() {
        NativeCliVersionMode::InPlace
    } else {
        NativeCliVersionMode::Unavailable
    };

    let mut manual_guidance: Vec<_> = installations
        .iter()
        .filter(|inst| Some(&inst.id) != managed_installation.as_ref() || !can_update)
        .map(|inst| NativeCliManualGuidance {
            installation_id: Some(inst.id.clone()),
            action: AppLifecycleAction::Update,
            source: inst.source,
            command: manual_update(inst, &companions),
        })
        .collect();
    if installations.is_empty() && !can_install {
        let (source, command) = manual_install(app, install_recipe.as_ref());
        manual_guidance.push(NativeCliManualGuidance {
            installation_id: None,
            action: AppLifecycleAction::Install,
            source,
            command,
        });
    }

    NativeCliStatus {
        entry,
        installations,
        managed_installation,
        registered_path,
        registered_installation,
        workbench_installation: None,
        environment: local_environment(),
        version_mode,
        can_install,
        can_update,
        manual_guidance,
    }
}

pub(super) fn local_environment() -> AppInstallationEnvironment {
    if cfg!(target_os = "macos") {
        AppInstallationEnvironment::Macos
    } else {
        AppInstallationEnvironment::Linux
    }
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

pub(super) fn resolve_install_program(
    program: &'static str,
    env: &LocalReadEnvironment,
) -> Result<String, String> {
    match program {
        "bash" => {
            if !is_executable_file(Path::new("/bin/bash")) {
                return Err("host /bin/bash interpreter unavailable".into());
            }
            let has_curl = env
                .search_paths
                .iter()
                .map(PathBuf::as_path)
                .chain([Path::new("/usr/bin"), Path::new("/bin")])
                .any(|dir| is_executable_file(&dir.join("curl")));
            if !has_curl {
                return Err("host curl executable unavailable".into());
            }
            Ok("bash".into())
        }
        "npm" | "uv" => env
            .search_paths
            .iter()
            .map(|dir| dir.join(program))
            .find(|candidate| is_executable_file(candidate))
            .and_then(|path| path.into_os_string().into_string().ok())
            .ok_or_else(|| format!("host {program} executable required")),
        _ => Err("unsupported official installer program".into()),
    }
}

pub(super) fn collect_companions(
    env: &LocalReadEnvironment,
    installations: &[AppInstallation],
) -> Vec<String> {
    let mut dirs = Vec::new();
    let mut push_dir = |dir: PathBuf| {
        if dir.is_absolute() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    };
    for inst in installations {
        if let Some(parent) = Path::new(&inst.path).parent() {
            push_dir(parent.to_path_buf());
        }
    }
    for dir in &env.search_paths {
        push_dir(dir.clone());
    }
    for base in ["/usr/bin", "/bin"] {
        push_dir(PathBuf::from(base));
    }

    let mut companions = Vec::new();
    for dir in dirs {
        for tool in ["brew", "npm", "bun", "pnpm", "volta", "uv"] {
            let candidate = dir.join(tool);
            if is_executable_file(&candidate)
                && let Ok(text) = candidate.into_os_string().into_string()
                && !companions.contains(&text)
            {
                companions.push(text);
            }
        }
    }
    companions
}

fn manual_install(
    app: AppId,
    recipe: Option<&native_cli::InstallCommand>,
) -> (AppInstallationSource, Option<String>) {
    let platform =
        if cfg!(target_os = "macos") { ManualPlatform::MacOs } else { ManualPlatform::Linux };
    let command =
        manual_commands::commands_for(app, platform, ManualMethod::Native, ManualAction::Install)
            .into_iter()
            .next()
            .or_else(|| {
                manual_commands::commands_for(
                    app,
                    platform,
                    ManualMethod::Npm,
                    ManualAction::Install,
                )
                .into_iter()
                .next()
            })
            .map(|cmd| cmd.text);
    let source = match recipe.map(|r| r.program) {
        Some("npm" | "uv") => AppInstallationSource::System,
        Some(_) => AppInstallationSource::Native,
        None if command.is_some() => AppInstallationSource::System,
        None => AppInstallationSource::Unknown,
    };
    (source, command)
}

fn manual_update(inst: &AppInstallation, companions: &[String]) -> Option<String> {
    if inst.source != AppInstallationSource::Unknown {
        let single = AppInstallationReport { installations: vec![inst.clone()] };
        if let Ok(plan) = update::plan(&single, &inst.id, companions) {
            return Some(manual_commands::posix_argv(&plan.command.program, &plan.command.args));
        }
    }
    if let Some(package) = expected_npm_package(inst.app_id)
        && inst
            .real_path
            .as_deref()
            .is_some_and(|real| verified_node_modules_package(Path::new(real), package))
    {
        let npm_bin = Path::new(&inst.path).with_file_name("npm");
        let program = if is_executable_file(&npm_bin) {
            npm_bin.to_string_lossy().into_owned()
        } else {
            "npm".into()
        };
        return Some(manual_commands::posix_argv(
            &program,
            &["install".into(), "--global".into(), package.into()],
        ));
    }
    None
}

fn expected_npm_package(app: AppId) -> Option<&'static str> {
    if app == AppId::Omp { Some("@oh-my-pi/pi-coding-agent") } else { npm::package_name(app) }
}

fn read_manifest(path: &Path) -> Option<serde_json::Value> {
    use std::os::unix::fs::OpenOptionsExt;
    const LIMIT: u64 = 1024 * 1024;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > LIMIT {
        return None;
    }
    serde_json::from_reader(file.take(LIMIT)).ok()
}

fn verified_node_modules_package(real: &Path, expected_package: &str) -> bool {
    real.ancestors().skip(1).any(|dir| {
        let in_node_modules = dir.parent().is_some_and(|parent| {
            parent.ends_with("node_modules")
                || (parent
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with('@'))
                    && parent.parent().is_some_and(|grand| grand.ends_with("node_modules")))
        });
        in_node_modules
            && read_manifest(&dir.join("package.json"))
                .is_some_and(|manifest| manifest["name"].as_str() == Some(expected_package))
    })
}

pub(super) fn promote_verified_npm_sources(installations: &mut [AppInstallation]) {
    for inst in installations {
        if inst.source == AppInstallationSource::Unknown
            && let Some(package) = expected_npm_package(inst.app_id)
            && let Some(real) = inst.real_path.as_deref()
            && verified_node_modules_package(Path::new(real), package)
        {
            inst.source = AppInstallationSource::System;
        }
    }
}

pub(super) fn check_cancellation() -> Result<(), String> {
    if app_lifecycle::operations::current().is_some_and(|operation| operation.is_cancelled()) {
        return Err("operation cancelled".into());
    }
    Ok(())
}
