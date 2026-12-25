pub use super::native_cli::{LocalReadEnvironment, native_cli_entry};
use super::{
    native_cli::installation_id,
    registry::{
        has_acp_runtime_component, matches_command_name, valid_command_token, validate_lexical_path,
    },
    report, version,
};
use std::{
    collections::HashSet,
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    time::Duration,
};
use vw_api_app_identity::{
    AppId, AppInstallation, AppInstallationEnvironment, AppInstallationReport,
    AppInstallationRuntimeStatus, AppInstallationSource,
};

fn validate_roots(env: &LocalReadEnvironment) -> io::Result<()> {
    if !env.home.is_absolute()
        || !env.applications.is_absolute()
        || env.search_paths.len() > 64
        || env.search_paths.iter().any(|p| !p.is_absolute())
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid host roots"));
    }
    if !env.home.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "execution host home unavailable"));
    }
    Ok(())
}

fn cli_command(app: AppId) -> io::Result<String> {
    app_catalog::catalog::catalog()
        .into_iter()
        .find(|c| c.metadata.id == app)
        .and_then(|c| c.metadata.cli_command)
        .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "no CLI for application"))
}

fn cli_entries<'a>(
    app: AppId,
    command: &'a str,
    env: &'a LocalReadEnvironment,
    include_applications: bool,
) -> impl Iterator<Item = io::Result<PathBuf>> + 'a {
    let bundles = [
        "Codex.app/Contents/Resources",
        "ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS",
    ]
    .into_iter()
    .filter(move |_| include_applications && cfg!(target_os = "macos") && app == AppId::Codex)
    .map(move |relative| env.applications.join(relative))
    .filter(move |directory| !env.search_paths.contains(directory));
    env.search_paths.iter().cloned().chain(bundles).filter_map(move |directory| {
        let path = directory.join(command);
        match path.symlink_metadata() {
            Ok(metadata) if !metadata.is_dir() => Some(Ok(path)),
            Ok(_) => None,
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => Some(Err(error)),
        }
    })
}

#[cfg(target_os = "macos")]
pub fn locate_cli(app: AppId, env: &LocalReadEnvironment) -> io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    validate_roots(env)?;
    let command = cli_command(app)?;
    let path = cli_entries(app, &command, env, true)
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "CLI not installed"))??
        .canonicalize()?;
    let metadata = path.metadata()?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "CLI is not executable"));
    }
    Ok(path)
}

#[cfg(target_os = "macos")]
pub fn resolve_cli_installation(
    app: AppId,
    env: &LocalReadEnvironment,
    id: &vw_api_app_identity::AppInstallationId,
) -> io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;

    validate_roots(env)?;
    let command = cli_command(app)?;
    for path in cli_entries(app, &command, env, true) {
        let path = path?;
        if installation_id(&env.host_id, app, &path.to_string_lossy()) == *id {
            let metadata = match path.metadata() {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
                Err(error) => return Err(error),
            };
            return Ok(metadata.is_file() && metadata.permissions().mode() & 0o111 != 0);
        }
    }
    Ok(false)
}

pub fn read(app: AppId, env: &LocalReadEnvironment) -> io::Result<AppInstallationReport> {
    validate_roots(env)?;
    let command = cli_command(app)?;
    read_cli_registered(
        app,
        &command,
        env,
        &env.search_paths,
        None,
        true,
        |_| true,
        |path| version::probe_local_version(path, PROBE_TIMEOUT),
    )
}

const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
pub const HARN_INTEL_PROBE_TIMEOUT: Duration = Duration::from_secs(45);

pub fn copilot_probe_timeout(app: AppId) -> Option<Duration> {
    if app != AppId::Copilot || !cfg!(target_arch = "x86_64") {
        return None;
    }
    match std::env::consts::OS {
        "macos" => Some(Duration::from_secs(30)),
        "linux" => Some(Duration::from_secs(10)),
        _ => None,
    }
}

pub fn vendor_probe_timeout(app: AppId) -> Option<Duration> {
    match app {
        AppId::MiMoCode | AppId::CortexCode | AppId::Amp => {
            Some(Duration::from_secs(if cfg!(target_arch = "x86_64") { 20 } else { 5 }))
        }
        _ => None,
    }
}

pub fn native_cli_probe_path(
    app: AppId,
    directories: &[PathBuf],
) -> Result<std::ffi::OsString, std::env::JoinPathsError> {
    let sysctl = (app == AppId::CortexCode
        && cfg!(all(target_os = "macos", target_arch = "x86_64")))
    .then_some(Path::new("/usr/sbin"));
    std::env::join_paths(sysctl.into_iter().chain(directories.iter().map(PathBuf::as_path)))
}

pub const fn cursor_probe_timeout() -> Option<Duration> {
    if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some(Duration::from_secs(45))
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(Duration::from_secs(20))
    } else {
        None
    }
}

fn default_host_probe(
    app: AppId,
    home: &Path,
    paths: &OsStr,
    path: &Path,
) -> io::Result<version::VersionProbe> {
    if app == AppId::Junie {
        version::probe_junie_version(path, Duration::from_secs(5), home, paths)
    } else if let Some(timeout) = vendor_probe_timeout(app).or_else(|| copilot_probe_timeout(app)) {
        version::probe_host_version(path, timeout, home, paths)
    } else if app == AppId::Cursor
        && let Some(timeout) = cursor_probe_timeout()
    {
        version::probe_host_version(path, timeout, home, paths)
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        let timeout = match app {
            AppId::Harn => HARN_INTEL_PROBE_TIMEOUT,
            AppId::Aionrs
            | AppId::Goose
            | AppId::Kiro
            | AppId::VtCode
            | AppId::Stakpak
            | AppId::Poolside
            | AppId::Agy
            | AppId::Omp
            | AppId::Hermes => Duration::from_secs(20),
            _ => PROBE_TIMEOUT,
        };
        version::probe_host_version(path, timeout, home, paths)
    } else {
        version::probe_host_version(path, PROBE_TIMEOUT, home, paths)
    }
}

pub fn read_native_cli(
    entry: &vw_api_app_identity::AppCatalogEntry,
    env: &LocalReadEnvironment,
    probe_path: &[PathBuf],
    include_applications: bool,
) -> io::Result<AppInstallationReport> {
    read_native_cli_where(entry, env, probe_path, include_applications, |_| true)
}

pub fn read_native_cli_where(
    entry: &vw_api_app_identity::AppCatalogEntry,
    env: &LocalReadEnvironment,
    probe_path: &[PathBuf],
    include_applications: bool,
    accepts: impl Fn(&Path) -> bool,
) -> io::Result<AppInstallationReport> {
    read_native_cli_registered_where(
        entry,
        env,
        &env.search_paths,
        None,
        probe_path,
        include_applications,
        accepts,
    )
}

pub fn read_native_cli_with_probe(
    entry: &vw_api_app_identity::AppCatalogEntry,
    env: &LocalReadEnvironment,
    include_applications: bool,
    accepts: impl Fn(&Path) -> bool,
    probe: impl Fn(&Path) -> io::Result<version::VersionProbe>,
) -> io::Result<AppInstallationReport> {
    read_native_cli_registered_with_probe(
        entry,
        env,
        &env.search_paths,
        None,
        include_applications,
        accepts,
        probe,
    )
}

pub fn read_native_cli_registered(
    entry: &vw_api_app_identity::AppCatalogEntry,
    env: &LocalReadEnvironment,
    shell_path_dirs: &[PathBuf],
    registered_path: Option<&Path>,
    probe_path: &[PathBuf],
    include_applications: bool,
) -> io::Result<AppInstallationReport> {
    read_native_cli_registered_where(
        entry,
        env,
        shell_path_dirs,
        registered_path,
        probe_path,
        include_applications,
        |_| true,
    )
}

pub fn read_native_cli_registered_where(
    entry: &vw_api_app_identity::AppCatalogEntry,
    env: &LocalReadEnvironment,
    shell_path_dirs: &[PathBuf],
    registered_path: Option<&Path>,
    probe_path: &[PathBuf],
    include_applications: bool,
    accepts: impl Fn(&Path) -> bool,
) -> io::Result<AppInstallationReport> {
    let paths = native_cli_probe_path(entry.id, probe_path).map_err(io::Error::other)?;
    read_native_cli_registered_with_probe(
        entry,
        env,
        shell_path_dirs,
        registered_path,
        include_applications,
        accepts,
        |path| default_host_probe(entry.id, &env.home, &paths, path),
    )
}

pub fn read_native_cli_registered_with_probe(
    entry: &vw_api_app_identity::AppCatalogEntry,
    env: &LocalReadEnvironment,
    shell_path_dirs: &[PathBuf],
    registered_path: Option<&Path>,
    include_applications: bool,
    accepts: impl Fn(&Path) -> bool,
    probe: impl Fn(&Path) -> io::Result<version::VersionProbe>,
) -> io::Result<AppInstallationReport> {
    validate_roots(env)?;
    let Some(command) = entry.cli_command.as_deref() else {
        return Ok(AppInstallationReport { installations: vec![] });
    };
    if !valid_command_token(command) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid native CLI command"));
    }
    read_cli_registered(
        entry.id,
        command,
        env,
        shell_path_dirs,
        registered_path,
        include_applications,
        accepts,
        probe,
    )
}

fn usable_registered_entry(registered_path: Option<&Path>, command: &str) -> Option<PathBuf> {
    let raw = registered_path?;
    let clean = validate_lexical_path(raw).ok()?;
    let candidate = if clean.metadata().is_ok_and(|meta| meta.is_dir()) {
        clean.join(command)
    } else {
        let file_name = clean.file_name()?;
        if !matches_command_name(file_name, command) {
            return None;
        }
        clean
    };
    if has_acp_runtime_component(&candidate) {
        return None;
    }
    if !candidate.symlink_metadata().is_ok_and(|meta| !meta.is_dir()) {
        return None;
    }
    if candidate.canonicalize().ok().is_some_and(|real| has_acp_runtime_component(&real)) {
        return None;
    }
    Some(candidate)
}

#[allow(clippy::too_many_arguments)]
fn read_cli_registered(
    app: AppId,
    command: &str,
    env: &LocalReadEnvironment,
    shell_path_dirs: &[PathBuf],
    registered_path: Option<&Path>,
    include_applications: bool,
    accepts: impl Fn(&Path) -> bool,
    probe: impl Fn(&Path) -> io::Result<version::VersionProbe>,
) -> io::Result<AppInstallationReport> {
    let shell_default_entry =
        shell_path_dirs.iter().filter(|dir| dir.is_absolute()).map(|dir| dir.join(command)).find(
            |path| {
                !has_acp_runtime_component(path)
                    && path.symlink_metadata().is_ok_and(|meta| !meta.is_dir())
                    && accepts(path)
            },
        );
    let shell_default_real = shell_default_entry.as_ref().and_then(|path| path.canonicalize().ok());

    let registered_entry =
        usable_registered_entry(registered_path, command).filter(|path| accepts(path));
    let registered_real = registered_entry.as_ref().and_then(|path| path.canonicalize().ok());

    let mut seen_identities = HashSet::new();
    let mut installations = Vec::new();
    let candidates = registered_entry.iter().cloned().map(Ok).chain(cli_entries(
        app,
        command,
        env,
        include_applications,
    ));

    for path in candidates {
        let path = path?;
        if has_acp_runtime_component(&path) || !accepts(&path) {
            continue;
        }
        let real_path = path.canonicalize().ok();
        if real_path.as_ref().is_some_and(|real| has_acp_runtime_component(real)) {
            continue;
        }
        let identity = real_path.clone().unwrap_or_else(|| path.components().collect());
        if !seen_identities.insert(identity) {
            continue;
        }
        let probe = probe(&path)?;
        let entry = path.to_string_lossy().into_owned();
        let is_path_default = shell_default_entry.as_ref().is_some_and(|default_entry| {
            &path == default_entry
                || (real_path.is_some() && real_path.as_ref() == shell_default_real.as_ref())
        });
        installations.push(AppInstallation {
            id: installation_id(&env.host_id, app, &entry),
            app_id: app,
            target_host_id: env.host_id.clone(),
            environment: if cfg!(target_os = "macos") {
                AppInstallationEnvironment::Macos
            } else {
                AppInstallationEnvironment::Linux
            },
            path: entry,
            real_path: real_path.map(|p| p.to_string_lossy().into_owned()),
            source: AppInstallationSource::Unknown,
            is_path_default,
            version: probe.version,
            runtime_status: probe.runtime_status,
        });
    }
    let mut built =
        report::build(installations).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if let Some(reg_entry) = registered_entry.as_ref() {
        let reg_entry_str = reg_entry.to_string_lossy();
        let reg_real_str = registered_real.as_ref().map(|p| p.to_string_lossy());
        if let Some(index) = built.installations.iter().position(|inst| {
            matches!(inst.runtime_status, AppInstallationRuntimeStatus::Runnable)
                && (inst.path == reg_entry_str.as_ref()
                    || (reg_real_str.is_some()
                        && inst.real_path.as_deref() == reg_real_str.as_deref()))
        }) && index > 0
        {
            let top = built.installations.remove(index);
            built.installations.insert(0, top);
        }
    }
    Ok(built)
}

#[cfg(all(test, unix))]
#[path = "read_tests.rs"]
mod tests;
