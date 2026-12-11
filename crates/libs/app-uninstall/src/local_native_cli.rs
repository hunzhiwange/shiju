//! Rebuild native plans against the isolated write view and verify the same entry after writing.
use super::{LocalReadEnvironment, WriteEnvironment, validate};
use app_discovery::{read, version};
use app_lifecycle::{
    native_cli::{self, Channel, HostPlatform},
    process,
};
use app_versions::latest::{self, NpmReleaseSource, UnknownReason};
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    time::Duration,
};

#[path = "local_native_cli_channels.rs"]
mod channels;
#[path = "local_native_cli_employee.rs"]
pub(super) mod employee;
#[cfg(test)]
pub(super) use channels::apply_archive_fixture;
use vw_api_app_identity::{
    AppCatalogEntry, AppId, AppInstallation, AppInstallationEnvironment,
    AppInstallationRuntimeStatus, AppInstallationSource,
};
use vw_api_app_operations::{
    AppActionPreviewRequest, AppActionTarget, AppLifecycleAction, NativeCliManualGuidance,
    NativeCliStatus, NativeCliVersionMode,
};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Plan {
    Npm {
        source: NpmReleaseSource,
        command: String,
        version: String,
        previous: Option<AppInstallation>,
    },
    Reviewed(channels::Plan),
}

impl Plan {
    pub(super) fn source(&self) -> AppInstallationSource {
        match self {
            Self::Npm { .. } => AppInstallationSource::System,
            Self::Reviewed(plan) => plan.source,
        }
    }
}

fn entry(app: AppId) -> Result<AppCatalogEntry, String> {
    let mut entry = read::native_cli_entry(app).ok_or("unknown native CLI application")?;
    if let Some(recipe) =
        HostPlatform::current().and_then(|platform| native_cli::registered(app, platform))
    {
        entry.cli_command = Some(recipe.executable.into());
    }
    Ok(entry)
}

fn platform_npm_source(app: AppId) -> Option<NpmReleaseSource> {
    native_cli::npm_source(app, HostPlatform::current()?)
}

pub async fn native_cli_releases(
    client: &reqwest::Client,
    app: AppId,
) -> Result<Vec<String>, UnknownReason> {
    let platform = HostPlatform::current().ok_or(UnknownReason::Unsupported)?;
    if app == AppId::ShiJu {
        return employee::releases(client, employee::OFFICIAL_RELEASE_API).await;
    }
    if let Some(recipe) = native_cli::registered(app, platform)
        && let Channel::ExistingNative { releases } = recipe.channel
        && !releases.is_empty()
    {
        return Ok(releases.iter().map(|version| (*version).into()).collect());
    }
    if let Some(recipe) = native_cli::registered(app, platform)
        && let Some(archives) = recipe.channel.archives()
    {
        return if archives.is_empty() {
            Err(UnknownReason::NoSuitableRelease)
        } else {
            Ok(archives.iter().map(|release| release.version.into()).collect())
        };
    }
    latest::npm_source_releases(client, platform_npm_source(app).ok_or(UnknownReason::Unsupported)?)
        .await
}

fn tool_paths(prefix: &Path, write: &WriteEnvironment) -> [PathBuf; 4] {
    [
        prefix.join("bin"),
        write.npm.parent().expect("validated absolute npm path").into(),
        "/usr/bin".into(),
        "/bin".into(),
    ]
}

fn isolated(env: &LocalReadEnvironment, write: &WriteEnvironment) -> LocalReadEnvironment {
    LocalReadEnvironment {
        host_id: env.host_id.clone(),
        home: write.prefix.clone(),
        search_paths: vec![write.prefix.join("bin")],
        // Exclude any application-bundled CLI from the execution view.
        applications: write.prefix.join("Applications"),
    }
}

// Both adapters are stdio servers. Corust reports its protocol implementation
// version, so only a reviewed executable digest can identify the release.
pub(super) fn probe_adapter(
    recipe: &native_cli::Recipe,
    path: &Path,
    search_path: &std::ffi::OsStr,
) -> std::io::Result<version::VersionProbe> {
    let corust_release = if recipe.app == AppId::CorustAgent {
        let release =
            path.canonicalize().ok().and_then(|real| channels::digest(&real).ok()).and_then(
                |digest| recipe.channel.archives()?.iter().find(|a| a.executable_sha256 == digest),
            );
        let Some(release) = release else {
            return Ok(version::VersionProbe {
                installed: true,
                version: None,
                runtime_status: AppInstallationRuntimeStatus::ProbeFailed {
                    reason: vw_api_app_identity::AppInstallationProbeFailure::InvalidVersionOutput,
                },
            });
        };
        Some(release.version)
    } else {
        None
    };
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
        let reported = info["version"].as_str()?;
        match (&recipe.channel, info["name"].as_str()?) {
            (Channel::Npm { source, .. }, "glm-acp-agent") if recipe.app == AppId::GlmAgent => {
                source.version(reported).map(|version| version.to_string())
            }
            (Channel::Archive(_), "corust-acp") if reported == "0.1.0" => {
                corust_release.map(str::to_owned)
            }
            _ => None,
        }
    })
}

fn observed(
    entry: &AppCatalogEntry,
    env: &LocalReadEnvironment,
    paths: &[PathBuf],
    include_applications: bool,
) -> Result<Vec<AppInstallation>, String> {
    let result = if matches!(entry.id, AppId::GlmAgent | AppId::CorustAgent) {
        let recipe = HostPlatform::current()
            .and_then(|host| native_cli::registered(entry.id, host))
            .ok_or("adapter recipe unavailable on this host")?;
        let search_path =
            read::native_cli_probe_path(entry.id, paths).map_err(|_| "invalid probe PATH")?;
        read::read_native_cli_with_probe(
            entry,
            env,
            include_applications,
            |_| true,
            |path| probe_adapter(recipe, path, &search_path),
        )
    } else {
        read::read_native_cli_where(entry, env, paths, include_applications, |path| {
            accepts_native_entry(entry.id, path)
        })
    };
    let mut installations = result
        .map(|result| result.installations)
        .map_err(|_| "native CLI discovery unavailable".to_owned())?;
    if entry.id == AppId::Hermes {
        for inst in &mut installations {
            let path = Path::new(&inst.path);
            if path
                .parent()
                .and_then(Path::parent)
                .is_some_and(|prefix| channels::owns_hermes(prefix, path))
            {
                inst.source = AppInstallationSource::Native;
            }
        }
    }
    Ok(installations)
}

pub(super) fn discover_existing(
    app: AppId,
    env: &LocalReadEnvironment,
    write: &WriteEnvironment,
) -> Result<Vec<AppInstallation>, String> {
    let mut paths = env.search_paths.clone();
    paths.extend(write.npm.parent().map(Path::to_owned));
    paths.extend(["/usr/bin".into(), "/bin".into()]);
    observed(&entry(app)?, env, &paths, true)
}

fn accepts_native_entry(app: AppId, path: &Path) -> bool {
    if !matches!(app, AppId::Harn | AppId::Nova) {
        return true;
    }
    let Ok(real) = path.canonicalize() else { return false };
    if !real.is_file() {
        return false;
    }
    if app == AppId::Harn {
        // ACP installs a launcher and a patched worker next to its pipeline.
        return real.file_name().is_some_and(|name| name == "harn")
            && real.parent().is_some_and(|root| {
                !root.join("harn-native").exists() && !root.join("shiju_stdio.py").exists()
            });
    }

    // Resolve npm's actual bin and package metadata before probing. Other products also
    // publish a `nova` command, and the ACP snapshot retains the original npm metadata.
    const NOVA_PACKAGE: &str = "@compass-ai/nova";
    const NOVA_BIN: &str = "scripts/bin-wrapper.mjs";
    let Some(package) = real.ancestors().nth(2) else { return false };
    package.ends_with(Path::new("node_modules").join(NOVA_PACKAGE))
        && real == package.join(NOVA_BIN)
        && !package.join("dist/shiju-session-model.mjs").exists()
        && !package.join("dist/shiju-session-mcp.mjs").exists()
        && read_manifest(&package.join("package.json")).is_some_and(|manifest| {
            manifest["name"].as_str() == Some(NOVA_PACKAGE)
                && manifest["bin"]["nova"].as_str() == Some(NOVA_BIN)
        })
}

fn owned_npm_installation(
    entry: &AppCatalogEntry,
    isolated: &LocalReadEnvironment,
    write: &WriteEnvironment,
    source: NpmReleaseSource,
    command: &str,
) -> Result<Option<AppInstallation>, String> {
    if owned_package(&write.prefix, source, command).is_none() {
        return Ok(None);
    }
    Ok(observed(entry, isolated, &tool_paths(&write.prefix, write), false)?
        .into_iter()
        .find(|inst| owns(inst, &write.prefix, source, command)))
}

fn observed_reviewed(
    recipe: &native_cli::Recipe,
    entry: &AppCatalogEntry,
    isolated: &LocalReadEnvironment,
    write: &WriteEnvironment,
) -> Result<Vec<AppInstallation>, String> {
    if !channels::owns_path(recipe, &write.prefix) {
        return Ok(Vec::new());
    }
    observed(entry, isolated, &tool_paths(&write.prefix, write), false)
}

pub fn native_cli_status(
    app: AppId,
    env: &LocalReadEnvironment,
    write: Option<&WriteEnvironment>,
) -> Result<NativeCliStatus, String> {
    let entry = entry(app)?;
    if app == AppId::ShiJu {
        return employee::status(entry, env, acp_agent_registry::employee_acp_executable());
    }
    let mut search_paths = env.search_paths.clone();
    search_paths.extend(["/usr/bin".into(), "/bin".into()]);
    let mut installations = observed(&entry, env, &search_paths, true)?;
    let write_env = write
        .map(|write| (write, isolated(env, write)))
        .filter(|(write, host)| validate(write, host).is_ok());
    let source = platform_npm_source(app);
    let reviewed =
        HostPlatform::current().and_then(|platform| native_cli::registered(app, platform));
    let mut can_install = false;
    let mut managed_installation = None;
    let mut can_update = false;
    if let (Some(source), Some((write, host)), Some(command)) =
        (source, write_env.as_ref(), entry.cli_command.as_deref())
    {
        let managed = owned_npm_installation(&entry, host, write, source, command)?;
        let npm_available = verify_npm_script_policy(app, write).is_ok();
        if let Some(mut inst) = managed {
            inst.source = AppInstallationSource::System;
            managed_installation = Some(inst.id.clone());
            can_update =
                npm_available && comparable(&inst, &write.prefix, source, command).is_some();
            merge_managed(&mut installations, inst);
        }
        can_install = npm_available
            && installations.is_empty()
            && install_slot(&write.prefix, source, command).is_ok();
    } else if let (Some(recipe), Some((write, host))) = (reviewed, write_env.as_ref()) {
        let managed = observed_reviewed(recipe, &entry, host, write)?;
        let (known, may_install, may_update) = channels::status(recipe, &write.prefix, managed);
        if let Some(inst) = known {
            managed_installation = Some(inst.id.clone());
            merge_managed(&mut installations, inst);
        }
        can_install = installations.is_empty() && may_install;
        can_update = may_update;
    }
    let mut manual_guidance: Vec<_> = installations
        .iter()
        .filter(|inst| Some(&inst.id) != managed_installation.as_ref() || !can_update)
        .map(|inst| NativeCliManualGuidance {
            installation_id: Some(inst.id.clone()),
            action: AppLifecycleAction::Update,
            source: inst.source,
            command: if Some(&inst.id) == managed_installation.as_ref() {
                None
            } else {
                manual_update(inst, env)
            },
        })
        .collect();
    if installations.is_empty() && !can_install {
        let command = latest::native_cli_npm_source(app).map(|release| {
            app_lifecycle::manual_commands::posix_argv(
                "npm",
                &["install".into(), "--global".into(), release.package.into()],
            )
        });
        manual_guidance.push(NativeCliManualGuidance {
            installation_id: None,
            action: AppLifecycleAction::Install,
            source: if command.is_some() {
                AppInstallationSource::System
            } else {
                AppInstallationSource::Unknown
            },
            command,
        });
    }
    Ok(NativeCliStatus {
        entry,
        workbench_installation: None,
        installations,
        managed_installation,
        environment: local_environment(),
        version_mode: if source.is_some() {
            NativeCliVersionMode::Selectable
        } else {
            match reviewed.map(|recipe| &recipe.channel) {
                Some(channel)
                    if channel.archives().is_some_and(|releases| !releases.is_empty()) =>
                {
                    NativeCliVersionMode::FixedRelease
                }
                Some(Channel::ExistingNative { releases }) if !releases.is_empty() => {
                    NativeCliVersionMode::FixedRelease
                }
                Some(Channel::Official(_) | Channel::ExistingNative { .. }) => {
                    NativeCliVersionMode::InPlace
                }
                _ => NativeCliVersionMode::Unavailable,
            }
        },
        can_install,
        can_update,
        manual_guidance,
    })
}

fn local_environment() -> AppInstallationEnvironment {
    if cfg!(target_os = "macos") {
        AppInstallationEnvironment::Macos
    } else {
        AppInstallationEnvironment::Linux
    }
}

fn merge_managed(installations: &mut Vec<AppInstallation>, mut inst: AppInstallation) {
    if let Some(current) = installations.iter_mut().find(|current| current.id == inst.id) {
        inst.is_path_default = current.is_path_default;
        *current = inst;
    } else {
        inst.is_path_default = installations.is_empty();
        installations.push(inst);
    }
}

fn verify_npm_script_policy(app: AppId, write: &WriteEnvironment) -> Result<(), String> {
    let platform = HostPlatform::current().ok_or("unsupported native CLI host")?;
    if !native_cli::npm_allows_scripts(app, platform) {
        return Ok(());
    }
    let search_path =
        std::env::join_paths(tool_paths(&write.prefix, write)).map_err(|_| "invalid probe PATH")?;
    let version = version::probe_host_version(
        &write.npm,
        Duration::from_secs(5),
        &write.prefix,
        &search_path,
    )
    .ok()
    .and_then(|probe| probe.version)
    .and_then(|version| NpmReleaseSource { package: "", minimum_major: 0 }.version(&version));
    if !version.is_some_and(|version| (version.major, version.minor, version.patch) >= (11, 19, 1))
    {
        return Err("npm 11.19.1 or newer required for the lifecycle script allowlist".into());
    }
    Ok(())
}

fn manual_update(inst: &AppInstallation, env: &LocalReadEnvironment) -> Option<String> {
    use AppInstallationSource::*;
    if matches!(inst.source, Unknown | System)
        && let Some(real) = inst.real_path.as_deref()
        && let Some(parent) = Path::new(real).ancestors().skip(1).find(|path| {
            path.parent().is_some_and(|parent| {
                parent.ends_with("node_modules")
                    || (parent
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with('@'))
                        && parent.parent().is_some_and(|dir| dir.ends_with("node_modules")))
            })
        })
        && let Some(manifest) = read_manifest(&parent.join("package.json"))
        && let Some(package) = manifest["name"].as_str()
        && (latest::native_cli_npm_source(inst.app_id)
            .is_some_and(|source| source.package == package)
            || (inst.app_id == AppId::OpenCode && package == "opencode-ai"))
    {
        // Only display a package manager from the detected installation's directory.
        let npm = Path::new(&inst.path).with_file_name("npm");
        return npm.is_file().then(|| {
            app_lifecycle::manual_commands::posix_argv(
                &npm.to_string_lossy(),
                &["install".into(), "--global".into(), package.into()],
            )
        });
    }
    if matches!(inst.source, Unknown) {
        return None;
    }
    let companions: Vec<_> = env
        .search_paths
        .iter()
        .flat_map(|dir| ["brew", "npm", "bun", "pnpm", "volta"].map(|name| dir.join(name)))
        .filter(|path| path.is_file())
        .filter_map(|path| path.into_os_string().into_string().ok())
        .collect();
    let report = vw_api_app_identity::AppInstallationReport { installations: vec![inst.clone()] };
    let command = app_lifecycle::update::plan(&report, &inst.id, &companions).ok()?.command;
    Some(app_lifecycle::manual_commands::posix_argv(&command.program, &command.args))
}

fn package_path(prefix: &Path, source: NpmReleaseSource) -> PathBuf {
    prefix.join("lib/node_modules").join(source.package)
}

fn absent(path: &Path) -> bool {
    path.symlink_metadata().is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
}

fn protected_directories(
    prefix: &Path,
    source: NpmReleaseSource,
    create: bool,
) -> Result<(), String> {
    let package = package_path(prefix, source);
    let parent = package.parent().ok_or("invalid native CLI package path")?;
    let mut paths = std::iter::once(prefix.join("bin"))
        .chain(parent.ancestors().take_while(|path| *path != prefix).map(Path::to_owned))
        .collect::<Vec<_>>();
    paths.reverse();
    for path in paths {
        if absent(&path) {
            if !create {
                continue;
            }
            fs::create_dir(&path).map_err(|_| "cannot create managed CLI directory")?;
        }
        if !path.symlink_metadata().is_ok_and(|metadata| metadata.is_dir()) {
            return Err("unsafe managed CLI directory".into());
        }
    }
    Ok(())
}

fn install_slot(prefix: &Path, source: NpmReleaseSource, command: &str) -> Result<(), String> {
    protected_directories(prefix, source, false)?;
    if !absent(&prefix.join("bin").join(command)) || !absent(&package_path(prefix, source)) {
        return Err("managed CLI installation slot is occupied".into());
    }
    Ok(())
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

struct OwnedPackage {
    relative_bin: PathBuf,
    version: String,
}

fn owned_package(prefix: &Path, source: NpmReleaseSource, command: &str) -> Option<OwnedPackage> {
    use std::os::unix::fs::PermissionsExt;
    let package = package_path(prefix, source);
    // A symlinked package, parent, or manifest can grant false ownership.
    if package.canonicalize().ok()? != package {
        return None;
    }
    let manifest = read_manifest(&package.join("package.json"))?;
    if manifest["name"].as_str()? != source.package {
        return None;
    }
    let bin = &manifest["bin"];
    let bin = bin.get(command).and_then(serde_json::Value::as_str).or_else(|| {
        (source.package.rsplit('/').next() == Some(command)).then(|| bin.as_str()).flatten()
    })?;
    let relative_bin = PathBuf::from(bin);
    if relative_bin.as_os_str().is_empty()
        || relative_bin
            .components()
            .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
    {
        return None;
    }
    let real = package.join(&relative_bin).canonicalize().ok()?;
    let entry = prefix.join("bin").join(command);
    let metadata = real.metadata().ok()?;
    if !real.starts_with(&package)
        || !metadata.is_file()
        || metadata.permissions().mode() & 0o111 == 0
        || !entry.symlink_metadata().ok()?.is_symlink()
        || entry.canonicalize().ok()? != real
        || protected_directories(prefix, source, false).is_err()
    {
        return None;
    }
    Some(OwnedPackage { relative_bin, version: manifest["version"].as_str()?.into() })
}

fn owns(inst: &AppInstallation, prefix: &Path, source: NpmReleaseSource, command: &str) -> bool {
    let entry = prefix.join("bin").join(command);
    Path::new(&inst.path) == entry
        && entry.canonicalize().ok().as_deref() == inst.real_path.as_deref().map(Path::new)
        && owned_package(prefix, source, command).is_some()
}

fn comparable(
    inst: &AppInstallation,
    prefix: &Path,
    source: NpmReleaseSource,
    command: &str,
) -> Option<String> {
    let installed = inst.version.as_ref()?;
    let package = owned_package(prefix, source, command)?;
    (inst.runtime_status == AppInstallationRuntimeStatus::Runnable
        && source.version(installed).is_some()
        && *installed == package.version)
        .then(|| installed.clone())
}

pub(super) fn preview(
    request: &AppActionPreviewRequest,
    env: &LocalReadEnvironment,
    write: &WriteEnvironment,
) -> Result<Option<Plan>, String> {
    if request.app_id == AppId::ShiJu {
        return Err(employee::OFFICIAL_UPDATER_REQUIRED.into());
    }
    if matches!(request.target, AppActionTarget::OpenCodeCliVersion { .. })
        && request.app_id != AppId::OpenCode
    {
        return Err("legacy OpenCode target requires OpenCode".into());
    }
    if request.action != AppLifecycleAction::Uninstall
        && let Some(recipe) = HostPlatform::current()
            .and_then(|platform| native_cli::registered(request.app_id, platform))
        && !matches!(recipe.channel, Channel::Npm { .. })
    {
        let entry = entry(request.app_id)?;
        let host = isolated(env, write);
        let installations = observed_reviewed(recipe, &entry, &host, write)?;
        return channels::preview(recipe, request, &write.prefix, installations)
            .map(|plan| Some(Plan::Reviewed(plan)));
    }
    let Some((version, installation_id)) = request.target.cli_version() else {
        return Ok(None);
    };
    let source =
        platform_npm_source(request.app_id).ok_or("fixed versions unavailable on this host")?;
    let selected = source.version(version).ok_or("invalid fixed native CLI version")?;
    verify_npm_script_policy(request.app_id, write)?;
    let entry = entry(request.app_id)?;
    let command = entry.cli_command.as_deref().ok_or("native CLI executable unavailable")?;
    let host = isolated(env, write);
    let previous = match (request.action, installation_id) {
        (AppLifecycleAction::Install, None) => {
            install_slot(&write.prefix, source, command)?;
            None
        }
        (AppLifecycleAction::Update, Some(id)) => {
            let inst = owned_npm_installation(&entry, &host, write, source, command)?
                .filter(|inst| &inst.id == id)
                .ok_or("managed native CLI installation not found")?;
            let installed = comparable(&inst, &write.prefix, source, command)
                .and_then(|version| source.version(&version))
                .ok_or("installed native CLI version unavailable")?;
            if installed >= selected {
                return Err("select a newer native CLI version".into());
            }
            Some(inst)
        }
        _ => return Err("incompatible native CLI target".into()),
    };
    Ok(Some(Plan::Npm { source, command: command.into(), version: selected.to_string(), previous }))
}

fn probe_expected(
    app: AppId,
    prefix: &Path,
    write: &WriteEnvironment,
    source: NpmReleaseSource,
    command: &str,
    expected: &str,
) -> Result<OwnedPackage, String> {
    let entry = prefix.join("bin").join(command);
    let owned = owned_package(prefix, source, command)
        .filter(|owned| owned.version == expected && accepts_native_entry(app, &entry))
        .ok_or("native CLI package or entry did not match the requested release")?;
    let search_path =
        std::env::join_paths(tool_paths(prefix, write)).map_err(|_| "invalid probe PATH")?;
    let timeout = read::copilot_probe_timeout(app).unwrap_or(Duration::from_secs(5));
    let run = if app == AppId::GlmAgent {
        let recipe = HostPlatform::current()
            .and_then(|host| native_cli::registered(app, host))
            .ok_or("adapter recipe unavailable on this host")?;
        probe_adapter(recipe, &entry, &search_path)
    } else {
        version::probe_host_version(&entry, timeout, prefix, &search_path)
    }
    .map_err(|_| "native CLI version probe failed")?;
    if run.runtime_status != AppInstallationRuntimeStatus::Runnable
        || run.version.as_deref() != Some(expected)
    {
        return Err("requested native CLI version was not installed".into());
    }
    Ok(owned)
}

pub(super) fn run(
    plan: &Plan,
    request: &AppActionPreviewRequest,
    env: &LocalReadEnvironment,
    write: &WriteEnvironment,
) -> Result<(), String> {
    let Plan::Npm { source, command, version, previous } = plan else {
        let Plan::Reviewed(reviewed) = plan else { unreachable!() };
        return channels::run(reviewed, request, write);
    };
    let source = *source;
    let scratch = tempfile::Builder::new()
        .prefix(".native-cli-")
        .tempdir_in(&write.prefix)
        .map_err(|_| "private native CLI staging directory unavailable")?;
    let stage = scratch.path().join("prefix");
    fs::create_dir(&stage).map_err(|_| "native CLI staging prefix unavailable")?;
    let platform = HostPlatform::current().ok_or("unsupported native CLI host")?;
    let args = native_cli::npm_install_args(request.app_id, platform, version)?;
    let mut process =
        process::command(write.npm.to_str().ok_or("invalid npm path")?, &args, &[], None)?;
    let _config = process::WriteProcessEnvironment::new(
        stage.clone(),
        stage.clone(),
        write.npm.parent().ok_or("npm parent missing")?.into(),
    )
    .apply(&mut process)?;
    process::run_command(process)?;
    let owned = probe_expected(request.app_id, &stage, write, source, command, version)?;

    if preview(request, env, write)?.as_ref() != Some(plan) {
        return Err("installation changed during preparation".into());
    }
    check_cancellation()?;
    protected_directories(&write.prefix, source, true)?;
    let package = package_path(&write.prefix, source);
    let backup_package = scratch.path().join("previous-package");
    let entry = write.prefix.join("bin").join(command);
    let relative_link =
        Path::new("../lib/node_modules").join(source.package).join(owned.relative_bin);
    let new_link = scratch.path().join("new-entry");
    std::os::unix::fs::symlink(&relative_link, &new_link)
        .map_err(|_| "native CLI link preparation failed")?;
    let backup_link = scratch.path().join("previous-entry");
    if previous.is_some() {
        let link = fs::read_link(&entry).map_err(|_| "managed CLI entry changed")?;
        std::os::unix::fs::symlink(link, &backup_link)
            .map_err(|_| "native CLI entry backup failed")?;
        fs::rename(&package, &backup_package).map_err(|_| "native CLI package backup failed")?;
    }
    let result = fs::rename(package_path(&stage, source), &package)
        .map_err(|_| "native CLI package activation failed".to_owned());
    let package_activated = result.is_ok();
    let result = result.and_then(|()| {
        if previous.is_some() {
            fs::rename(&new_link, &entry)
        } else {
            std::os::unix::fs::symlink(&relative_link, &entry)
        }
        .map_err(|_| "native CLI entry activation failed".to_owned())
    });
    let entry_activated = result.is_ok();
    let result = result.and_then(|()| {
        probe_expected(request.app_id, &write.prefix, write, source, command, version).map(|_| ())
    });
    if result.is_err() {
        let restored_package = (!package_activated
            || fs::rename(&package, package_path(&stage, source)).is_ok())
            && (previous.is_none() || fs::rename(&backup_package, &package).is_ok());
        let restored_entry = !entry_activated
            || if previous.is_some() {
                fs::rename(&backup_link, &entry).is_ok()
            } else {
                fs::remove_file(&entry).is_ok()
            };
        if !restored_package || !restored_entry {
            // Retain the only copy of the previous release for host recovery.
            let _preserved = scratch.keep();
            return Err("native CLI rollback failed; backup retained in managed prefix".into());
        }
    }
    result
}

fn check_cancellation() -> Result<(), String> {
    if app_lifecycle::operations::current().is_some_and(|operation| operation.is_cancelled()) {
        return Err("operation cancelled".into());
    }
    Ok(())
}
