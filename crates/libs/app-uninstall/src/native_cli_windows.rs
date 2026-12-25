use app_discovery::{
    native_cli::{self as identity, LocalReadEnvironment},
    registry::{NativeCliRegistry, RegistryError},
    report, windows,
};
use app_lifecycle::{
    manual_commands::{self, ManualAction, ManualMethod, ManualPlatform},
    native_cli::{self, HostPlatform, InstallEnvironment},
    npm, operations, update,
};
use app_versions::latest::UnknownReason;
use std::{
    collections::HashSet,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
use vw_api_app_identity::{
    AppCatalogEntry, AppId, AppInstallation, AppInstallationEnvironment as Env, AppInstallationId,
    AppInstallationProbeFailure as Failure, AppInstallationReport,
    AppInstallationRuntimeStatus as Status, AppInstallationSource as Source,
};
use vw_api_app_operations::{
    AppActionPreviewRequest, AppActionTarget, AppLifecycleAction as Action,
    NativeCliManualGuidance, NativeCliStatus, NativeCliVersionMode as Mode, OpenCodeCliStatus,
};

#[path = "native_cli_windows_process.rs"]
pub(crate) mod process;

const OFFICIAL_UPDATER_REQUIRED: &str = "ShiJu CLI changes require the official host updater";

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
    pub source: Source,
    action: PlanAction,
}

#[derive(Debug, PartialEq, Eq)]
enum PlanAction {
    Install { program: String, args: Vec<String> },
    Update(update::UpdatePlan),
}

fn outside_acp(path: &Path) -> bool {
    !path.components().any(|part| part.as_os_str().eq_ignore_ascii_case("acp-runtime"))
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn regular(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    windows::local_path(path)
        && outside_acp(path)
        && path
            .symlink_metadata()
            .is_ok_and(|meta| meta.is_file() && meta.file_attributes() & 0x400 == 0)
}

fn absent(path: &Path) -> bool {
    path.symlink_metadata().is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

fn validate_environments(
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
) -> Result<(), String> {
    HostPlatform::current().ok_or("unsupported Windows host")?;
    if env.host_id.trim().is_empty() || env.host_id.contains('\0') {
        return Err("valid Windows host identifier required".into());
    }
    if !windows::local_path(&env.home)
        || !env.home.is_dir()
        || !windows::local_path(&env.applications)
        || !windows::local_path(&exec.registry_path)
        || !outside_acp(&exec.registry_path)
    {
        return Err("local Windows host paths required".into());
    }
    if env.search_paths.len() > 64
        || env.search_paths.iter().any(|p| !windows::local_path(p))
        || exec.shell_paths.iter().any(|p| !windows::local_path(p))
    {
        return Err("local Windows search paths required".into());
    }
    Ok(())
}

fn entry(app: AppId) -> Result<AppCatalogEntry, String> {
    let command = native_cli::executable(app).ok_or("unknown native CLI")?;
    let mut entry = identity::native_cli_entry(app).unwrap_or_else(|| AppCatalogEntry {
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

pub fn discover(app: AppId, env: &LocalReadEnvironment) -> Result<AppInstallationReport, String> {
    let exec = HostExecutionEnvironment::new(
        env.search_paths.clone(),
        env.home.join("native-cli-registry.json"),
    );
    let entry = entry(app)?;
    let tool = entry.cli_command.as_deref().ok_or("unknown native command")?;
    let installations = observe_all(app, tool, env, &exec.shell_paths, None)?;
    Ok(AppInstallationReport { installations })
}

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

pub async fn native_cli_releases(
    client: &reqwest::Client,
    app: AppId,
) -> Result<Vec<String>, UnknownReason> {
    HostPlatform::current().ok_or(UnknownReason::Unsupported)?;
    if app == AppId::ShiJu {
        return app_self_update::fetch_shiju_cli_release(
            client,
            app_self_update::OFFICIAL_RELEASE_API,
        )
        .await
        .map_err(|_| UnknownReason::Network)?
        .map(|r| vec![r.version().to_string()])
        .ok_or(UnknownReason::NoSuitableRelease);
    }
    Err(UnknownReason::Unsupported)
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > 1024 * 1024 {
        return None;
    }
    serde_json::from_reader(file.take(1024 * 1024)).ok()
}

fn expected_npm_package(app: AppId) -> Option<&'static str> {
    if app == AppId::Omp { Some("@oh-my-pi/pi-coding-agent") } else { npm::package_name(app) }
}

fn npm_shim_target(app: AppId, tool: &str, directory: &Path) -> Option<PathBuf> {
    let package_name = expected_npm_package(app)?;
    let package = directory.join("node_modules").join(package_name);
    let manifest = read_json(&package.join("package.json"))?;
    if manifest["name"].as_str()? != package_name {
        return None;
    }
    let bin = &manifest["bin"];
    let rel = bin.get(tool).and_then(|v| v.as_str()).or_else(|| bin.as_str())?;
    let target = package.join(rel);
    if !regular(&target) {
        return None;
    }
    if app == AppId::Nova
        && (!absent(&package.join("dist/shiju-session-model.mjs"))
            || !absent(&package.join("dist/shiju-session-mcp.mjs")))
    {
        return None;
    }
    Some(target)
}

fn accepts_windows_entry(app: AppId, path: &Path) -> bool {
    if !regular(path) {
        return false;
    }
    let Some(directory) = path.parent() else { return false };
    if app == AppId::Harn
        && (!absent(&directory.join("harn-native.exe"))
            || !absent(&directory.join("shiju_stdio.py")))
    {
        return false;
    }
    if app == AppId::Nova
        && directory.ancestors().take(3).any(|dir| {
            !absent(&dir.join("shiju-session-model.mjs"))
                || !absent(&dir.join("dist/shiju-session-model.mjs"))
        })
    {
        return false;
    }
    true
}

fn observation(
    app: AppId,
    host: &str,
    path: &Path,
    real: &Path,
    source: Source,
    is_path_default: bool,
    version: Option<String>,
) -> AppInstallation {
    AppInstallation {
        id: identity::installation_id(host, app, &path_key(path)),
        target_host_id: host.into(),
        app_id: app,
        environment: Env::Windows,
        path: path.to_string_lossy().into_owned(),
        real_path: Some(real.to_string_lossy().into_owned()),
        source,
        is_path_default,
        runtime_status: if version.is_some() {
            Status::Runnable
        } else {
            Status::ProbeFailed { reason: Failure::InvalidVersionOutput }
        },
        version,
    }
}

fn observe_candidate(
    app: AppId,
    tool: &str,
    host: &str,
    path: &Path,
    node: Option<&Path>,
    shell_default_key: Option<&str>,
) -> Option<AppInstallation> {
    if !accepts_windows_entry(app, path) {
        return None;
    }
    let directory = path.parent()?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let (real, source) = if ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat") {
        if app == AppId::Cursor
            && regular(&directory.join("node.exe"))
            && regular(&directory.join("index.js"))
        {
            (directory.join("index.js"), Source::Native)
        } else if let Some(bin) = npm_shim_target(app, tool, directory) {
            (bin, Source::System)
        } else {
            (path.to_path_buf(), Source::System)
        }
    } else {
        (path.to_path_buf(), Source::Native)
    };
    let sibling_node = directory.join("node.exe");
    let runtime = if regular(&sibling_node) { Some(sibling_node.as_path()) } else { node };
    let version = process::probe(app, path, &real, runtime).ok();
    let is_default = shell_default_key
        .is_some_and(|default_key| path_key(path) == default_key || path_key(&real) == default_key);
    Some(observation(app, host, path, &real, source, is_default, version))
}

fn observe_all(
    app: AppId,
    tool: &str,
    env: &LocalReadEnvironment,
    shell_paths: &[PathBuf],
    registered: Option<&Path>,
) -> Result<Vec<AppInstallation>, String> {
    if app == AppId::ShiJu {
        let mut found = Vec::new();
        if let Ok(path) = acp_agent_registry::employee_acp_executable()
            && regular(&path)
        {
            let version = process::probe(app, &path, &path, None).ok();
            found.push(observation(
                app,
                &env.host_id,
                &path,
                &path,
                Source::Native,
                false,
                version,
            ));
        }
        return Ok(found);
    }

    let valid_shell: Vec<_> =
        shell_paths.iter().filter(|p| windows::local_path(p) && outside_acp(p)).cloned().collect();
    let shell_default_key = windows::find_executable(tool, &valid_shell, Some(".EXE;.CMD;.BAT"))
        .filter(|p| accepts_windows_entry(app, p))
        .map(|p| path_key(&p));

    let valid_search: Vec<_> = env
        .search_paths
        .iter()
        .filter(|p| windows::local_path(p) && outside_acp(p))
        .cloned()
        .collect();
    let node = windows::find_executable("node", &valid_search, Some(".EXE")).filter(|n| regular(n));

    let mut candidates = Vec::new();
    if let Some(reg) = registered {
        candidates.push(reg.to_path_buf());
    }
    for dir in &valid_search {
        let slice = std::slice::from_ref(dir);
        if let Some(found) = windows::find_executable(tool, slice, Some(".EXE;.CMD;.BAT")) {
            candidates.push(found);
        }
    }

    let mut seen = HashSet::new();
    let mut raw = Vec::new();
    for candidate in candidates {
        let key = path_key(&candidate);
        if !seen.insert(key) {
            continue;
        }
        if let Some(inst) = observe_candidate(
            app,
            tool,
            &env.host_id,
            &candidate,
            node.as_deref(),
            shell_default_key.as_deref(),
        ) {
            raw.push(inst);
        }
    }
    let mut built = report::build(raw).map_err(str::to_owned)?;
    if let Some(reg) = registered {
        let reg_key = path_key(reg);
        if let Some(index) = built.installations.iter().position(|inst| {
            inst.runtime_status == Status::Runnable && path_key(Path::new(&inst.path)) == reg_key
        }) && index > 0
        {
            let top = built.installations.remove(index);
            built.installations.insert(0, top);
        }
    }
    Ok(built.installations)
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
        Ok(resolved) if accepts_windows_entry(app, &resolved) => Ok(Some(resolved)),
        _ => {
            let _ = registry.remove(host_id, app);
            Ok(None)
        }
    }
}

fn find_matching_installation<'a>(
    installations: &'a [AppInstallation],
    candidate: &Path,
) -> Option<&'a AppInstallation> {
    let key = path_key(candidate);
    installations.iter().find(|inst| {
        path_key(Path::new(&inst.path)) == key
            || inst.real_path.as_deref().is_some_and(|real| path_key(Path::new(real)) == key)
    })
}

pub fn native_cli_status(
    app: AppId,
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
) -> Result<NativeCliStatus, String> {
    validate_environments(env, exec)?;
    let entry = entry(app)?;
    let tool = entry.cli_command.clone().ok_or("unknown native command")?;
    if app == AppId::ShiJu {
        let installations = observe_all(app, &tool, env, &exec.shell_paths, None)?;
        let guidance = NativeCliManualGuidance {
            installation_id: installations.first().map(|i| i.id.clone()),
            action: if installations.is_empty() { Action::Install } else { Action::Update },
            source: Source::Native,
            command: Some(
                "Start-Process 'https://github.com/hunzhiwange/shiju/releases/latest'".into(),
            ),
        };
        return Ok(NativeCliStatus {
            entry,
            installations,
            managed_installation: None,
            registered_path: None,
            registered_installation: None,
            workbench_installation: None,
            environment: Env::Windows,
            version_mode: Mode::InPlace,
            can_install: false,
            can_update: false,
            manual_guidance: vec![guidance],
        });
    }

    let registry = NativeCliRegistry::new(&exec.registry_path);
    let active = active_registered_candidate(&registry, &env.host_id, app, &tool)?;
    let installations = observe_all(app, &tool, env, &exec.shell_paths, active.as_deref())?;

    let mut registered_path = None;
    let mut registered_installation = None;
    if let Some(candidate) = active.as_ref() {
        if let Some(matched) = find_matching_installation(&installations, candidate)
            .filter(|inst| inst.runtime_status == Status::Runnable)
        {
            registered_path = Some(matched.path.clone());
            registered_installation = Some(matched.id.clone());
        } else {
            let _ = registry.remove(&env.host_id, app);
        }
    }
    if registered_installation.is_none()
        && let Some(preferred) = installations.iter().find(|i| i.runtime_status == Status::Runnable)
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
        return Err(OFFICIAL_UPDATER_REQUIRED.into());
    }
    let entry = entry(app)?;
    let tool = entry.cli_command.as_deref().ok_or("unknown native command")?;
    let registry = NativeCliRegistry::new(&exec.registry_path);
    let Some(raw) = path.map(str::trim).filter(|s| !s.is_empty()) else {
        registry.remove(&env.host_id, app).map_err(|e| e.to_string())?;
        return native_cli_status(app, env, exec);
    };

    let candidate = NativeCliRegistry::resolve_candidate_executable(Path::new(raw), tool)
        .map_err(|e| e.to_string())?;
    if !accepts_windows_entry(app, &candidate) {
        return Err("managed runtime shim cannot be registered".into());
    }
    let installations = observe_all(app, tool, env, &exec.shell_paths, Some(&candidate))?;
    let matched = find_matching_installation(&installations, &candidate)
        .filter(|inst| inst.runtime_status == Status::Runnable)
        .ok_or("target CLI executable failed version probe")?;
    let reg_path = matched.path.clone();
    let reg_id = matched.id.clone();
    registry.set(&env.host_id, app, &candidate).map_err(|e| e.to_string())?;
    Ok(build_status(entry, env, exec, installations, Some(reg_path), Some(reg_id)))
}

fn system_powershell_dirs() -> Vec<PathBuf> {
    std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("SYSTEMROOT"))
        .map(PathBuf::from)
        .filter(|p| windows::local_path(p))
        .into_iter()
        .flat_map(|root| [root.join("System32\\WindowsPowerShell\\v1.0"), root.join("System32")])
        .collect()
}

fn resolve_install_program(
    program: &'static str,
    env: &LocalReadEnvironment,
) -> Result<String, String> {
    let search: Vec<_> = env
        .search_paths
        .iter()
        .filter(|p| windows::local_path(p) && outside_acp(p))
        .cloned()
        .collect();
    let found = match program {
        "npm" => windows::find_executable("npm", &search, Some(".CMD;.EXE")),
        "uv" => windows::find_executable("uv", &search, Some(".EXE")),
        "powershell" => {
            let mut dirs = search;
            dirs.extend(system_powershell_dirs());
            windows::find_executable("powershell", &dirs, Some(".EXE"))
        }
        _ => None,
    };
    found
        .filter(|p| regular(p))
        .and_then(|p| p.into_os_string().into_string().ok())
        .ok_or_else(|| format!("host Windows {program} executable required"))
}

fn collect_companions(
    env: &LocalReadEnvironment,
    installations: &[AppInstallation],
) -> Vec<String> {
    let mut dirs = Vec::new();
    let mut push_dir = |dir: PathBuf| {
        if windows::local_path(&dir) && outside_acp(&dir) && !dirs.contains(&dir) {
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
    for sys in system_powershell_dirs() {
        push_dir(sys);
    }

    let mut companions = Vec::new();
    for dir in &dirs {
        let slice = std::slice::from_ref(dir);
        for (tool, pathext) in [
            ("npm", ".CMD;.EXE"),
            ("bun", ".EXE;.CMD"),
            ("pnpm", ".CMD;.EXE"),
            ("volta", ".EXE;.CMD"),
            ("uv", ".EXE"),
            ("powershell", ".EXE"),
        ] {
            if let Some(found) = windows::find_executable(tool, slice, Some(pathext))
                && regular(&found)
                && let Ok(text) = found.into_os_string().into_string()
                && !companions.contains(&text)
            {
                companions.push(text);
            }
        }
    }
    companions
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
    let install_recipe = native_cli::official_install_command(app, InstallEnvironment::Windows);
    let install_tool_ready = install_recipe
        .as_ref()
        .is_some_and(|recipe| resolve_install_program(recipe.program, env).is_ok());
    let companions = collect_companions(env, &installations);
    let report = AppInstallationReport { installations: installations.clone() };
    let target_installation = registered_installation
        .as_ref()
        .and_then(|id| {
            installations
                .iter()
                .find(|inst| &inst.id == id && inst.runtime_status == Status::Runnable)
        })
        .or_else(|| installations.iter().find(|inst| inst.runtime_status == Status::Runnable));
    let target_update = target_installation.and_then(|target| {
        (target.source != Source::Unknown)
            .then(|| update::plan(&report, &target.id, &companions).ok())
            .flatten()
    });

    let can_install = installations.is_empty() && exec.may_install && install_tool_ready;
    let (can_update, managed_installation) = match (target_installation, target_update.is_some()) {
        (Some(target), true) if exec.may_update => (true, Some(target.id.clone())),
        _ => (false, None),
    };
    let version_mode = if install_recipe.is_some() || target_update.is_some() {
        Mode::InPlace
    } else {
        Mode::Unavailable
    };

    let fallback_doc =
        manual_commands::native_cli_documentation(app).map(|url| format!("Start-Process '{url}'"));
    let mut manual_guidance: Vec<_> = installations
        .iter()
        .filter(|inst| Some(&inst.id) != managed_installation.as_ref() || !can_update)
        .map(|inst| {
            let single = AppInstallationReport { installations: vec![inst.clone()] };
            let cmd = update::plan(&single, &inst.id, &companions)
                .ok()
                .map(|plan| {
                    let quoted_prog = plan.command.program.replace('\'', "''");
                    let args = plan
                        .command
                        .args
                        .iter()
                        .map(|a| format!("'{}'", a.replace('\'', "''")))
                        .collect::<Vec<_>>()
                        .join(" ");
                    if args.is_empty() {
                        format!("& '{quoted_prog}'")
                    } else {
                        format!("& '{quoted_prog}' {args}")
                    }
                })
                .or_else(|| fallback_doc.clone());
            NativeCliManualGuidance {
                installation_id: Some(inst.id.clone()),
                action: Action::Update,
                source: inst.source,
                command: cmd,
            }
        })
        .collect();
    if installations.is_empty() && !can_install {
        let cmd = manual_commands::commands_for(
            app,
            ManualPlatform::Windows,
            ManualMethod::Native,
            ManualAction::Install,
        )
        .into_iter()
        .next()
        .or_else(|| {
            manual_commands::commands_for(
                app,
                ManualPlatform::Windows,
                ManualMethod::Npm,
                ManualAction::Install,
            )
            .into_iter()
            .next()
        })
        .map(|c| c.text)
        .or(fallback_doc);
        manual_guidance.push(NativeCliManualGuidance {
            installation_id: None,
            action: Action::Install,
            source: if cmd.is_some() { Source::System } else { Source::Unknown },
            command: cmd,
        });
    }

    NativeCliStatus {
        entry,
        installations,
        managed_installation,
        registered_path,
        registered_installation,
        workbench_installation: None,
        environment: Env::Windows,
        version_mode,
        can_install,
        can_update,
        manual_guidance,
    }
}

fn discover_report(
    app: AppId,
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
) -> Result<AppInstallationReport, String> {
    let entry = entry(app)?;
    let tool = entry.cli_command.as_deref().ok_or("unknown native command")?;
    let registry = NativeCliRegistry::new(&exec.registry_path);
    let active = active_registered_candidate(&registry, &env.host_id, app, tool)?;
    let installations = observe_all(app, tool, env, &exec.shell_paths, active.as_deref())?;
    Ok(AppInstallationReport { installations })
}

pub fn preview(
    request: AppActionPreviewRequest,
    env: &LocalReadEnvironment,
    exec: &HostExecutionEnvironment,
) -> Result<Plan, String> {
    validate_environments(env, exec)?;
    let app = request.app_id;
    if app == AppId::ShiJu {
        return Err(OFFICIAL_UPDATER_REQUIRED.into());
    }
    let _entry = entry(app)?;
    if request.target.cli_version().is_some() {
        return Err("fixed native CLI version selection is no longer supported".into());
    }
    let report = discover_report(app, env, exec)?;
    let companions = collect_companions(env, &report.installations);
    let (source, action) = match (&request.action, &request.target) {
        (Action::Install, AppActionTarget::Environment { environment }) => {
            if !exec.may_install {
                return Err("install permission required".into());
            }
            if *environment != Env::Windows {
                return Err("Windows environment executor required".into());
            }
            if !report.installations.is_empty() {
                return Err("installation already exists".into());
            }
            let recipe = native_cli::official_install_command(app, InstallEnvironment::Windows)
                .ok_or("application has no reviewed official Windows installation recipe")?;
            let program = resolve_install_program(recipe.program, env)?;
            let source = if matches!(recipe.program, "npm" | "uv") {
                Source::System
            } else {
                Source::Native
            };
            (source, PlanAction::Install { program, args: recipe.args })
        }
        (Action::Update, AppActionTarget::Installation { installation_id }) => {
            if !exec.may_update {
                return Err("update permission required".into());
            }
            let inst = report
                .installations
                .iter()
                .find(|i| &i.id == installation_id)
                .ok_or("installation not found")?;
            if inst.source == Source::Unknown {
                return Err("unverified installation source".into());
            }
            let plan =
                update::plan(&report, installation_id, &companions).map_err(str::to_owned)?;
            (inst.source, PlanAction::Update(plan))
        }
        _ => return Err("incompatible Windows lifecycle target".into()),
    };
    Ok(Plan { request, source, action })
}

fn check_cancelled() -> Result<(), String> {
    if operations::current().is_some_and(|o| o.is_cancelled()) {
        return Err("operation cancelled".into());
    }
    Ok(())
}

fn postflight_read_environment(env: &LocalReadEnvironment) -> LocalReadEnvironment {
    let mut search_paths = env.search_paths.clone();
    for candidate in [
        env.home.join(".local\\bin"),
        env.home.join(".cargo\\bin"),
        env.home.join(".bun\\bin"),
        env.home.join("AppData\\Roaming\\npm"),
        env.home.join("AppData\\Local\\pnpm"),
        env.home.join("scoop\\shims"),
    ] {
        if search_paths.len() >= 64 {
            break;
        }
        if windows::local_path(&candidate)
            && candidate.is_dir()
            && !search_paths.contains(&candidate)
        {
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

pub fn run(
    plan: Plan,
    env: LocalReadEnvironment,
    exec: HostExecutionEnvironment,
) -> Result<(), String> {
    check_cancelled()?;
    let fresh = preview(plan.request.clone(), &env, &exec)?;
    if fresh != plan {
        return Err("installation changed since preview".into());
    }
    let (program, args, extra_env, path_prefix) = match &plan.action {
        PlanAction::Install { program, args } => (program.clone(), args.clone(), Vec::new(), None),
        PlanAction::Update(p) => (
            p.command.program.clone(),
            p.command.args.clone(),
            p.command.env.clone(),
            Some(p.command.path_prefix.as_str()),
        ),
    };
    process::run_host_command(&program, &args, &extra_env, path_prefix, &env)?;

    let postflight_env = postflight_read_environment(&env);
    let result = discover_report(plan.request.app_id, &postflight_env, &exec)?;
    if let PlanAction::Update(preview) = &plan.action
        && !preview.verify_result(&result)
    {
        return Err("selected installation postcondition failed".into());
    }
    let registered_target = match &plan.request.target {
        AppActionTarget::Installation { installation_id } => result
            .installations
            .iter()
            .find(|i| &i.id == installation_id && i.runtime_status == Status::Runnable)
            .or_else(|| result.installations.iter().find(|i| i.runtime_status == Status::Runnable)),
        _ => result.installations.iter().find(|i| i.runtime_status == Status::Runnable),
    }
    .ok_or("Windows installation postcondition failed")?;
    NativeCliRegistry::new(&exec.registry_path)
        .set(&env.host_id, plan.request.app_id, Path::new(&registered_target.path))
        .map_err(|e| e.to_string())?;
    Ok(())
}
