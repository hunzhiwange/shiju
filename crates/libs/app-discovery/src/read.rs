//! Local reads restricted to search roots selected by the execution-host administrator.
use super::{
    claude_desktop::{self, DesktopPlatform},
    report, version,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};
use vw_api_app_identity::{
    AppDesktopObservation, AppId, AppInstallation, AppInstallationEnvironment, AppInstallationId,
    AppInstallationSource, AppReadResponse,
};

pub struct LocalReadEnvironment {
    pub host_id: String,
    pub home: PathBuf,
    pub search_paths: Vec<PathBuf>,
    pub applications: PathBuf,
}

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
    // A desktop-launched gateway does not inherit the shell's application bundle PATH.
    // Only use fixed Codex locations under the authorized Applications root.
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
            Ok(_) => Some(Ok(path)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => Some(Err(error)),
        }
    })
}

/// Resolve the path-default CLI without a version subprocess or ambient PATH.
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

fn installation_id(host: &str, app: AppId, entry: &str) -> AppInstallationId {
    // Preserve the original opaque ID for existing Grok Build installations.
    let key =
        if app == AppId::GrokBuild { "grok".into() } else { app_catalog::catalog::app_id_key(app) };
    // Length-delimited components avoid collisions across host/path boundaries.
    let id = format!("{}:{host}:{}:{key}:{}:{entry}", host.len(), key.len(), entry.len());
    AppInstallationId(URL_SAFE_NO_PAD.encode(id))
}

/// Revalidate an installation from the authorized search roots without running its CLI.
#[cfg(target_os = "macos")]
pub fn resolve_cli_installation(
    app: AppId,
    env: &LocalReadEnvironment,
    id: &AppInstallationId,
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

/// Blocking host IO. Caller must authenticate and authorize this exact environment first.
pub fn read(app: AppId, env: &LocalReadEnvironment) -> io::Result<AppReadResponse> {
    validate_roots(env)?;
    if app == AppId::ClaudeDesktop {
        let platform =
            if cfg!(target_os = "macos") { DesktopPlatform::Macos } else { DesktopPlatform::Linux };
        let base = if platform == DesktopPlatform::Linux {
            env.home.join(".config")
        } else {
            env.home.clone()
        };
        let presence = claude_desktop::probe(platform, &base, &env.applications)?;
        let display = |paths: Vec<PathBuf>| {
            paths.into_iter().map(|p| p.to_string_lossy().into_owned()).collect()
        };
        return Ok(AppReadResponse {
            installations: vec![],
            desktop: Some(AppDesktopObservation {
                supported: presence.supported,
                app_bundles: presence.app_bundles.map(display),
                config_directories: display(presence.config_directories),
            }),
        });
    }
    let command = cli_command(app)?;
    read_cli(
        app,
        &command,
        env,
        true,
        |_| true,
        |path| version::probe_local_version(path, PROBE_TIMEOUT),
    )
}

const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
/// Harn's first Intel launch can spend over 20 seconds in Rosetta translation.
pub const HARN_INTEL_PROBE_TIMEOUT: Duration = Duration::from_secs(45);

/// Copilot starts a native dependency through its npm launcher. Cold starts
/// can exceed the default discovery and install deadlines on x64 hosts.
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

/// Use the same bounded window for discovery and staged/activated binaries.
/// MiMo on x64 already exceeds the default even on repeated warm starts.
pub fn vendor_probe_timeout(app: AppId) -> Option<Duration> {
    match app {
        AppId::MiMoCode | AppId::CortexCode | AppId::Amp => {
            Some(Duration::from_secs(if cfg!(target_arch = "x86_64") { 20 } else { 5 }))
        }
        _ => None,
    }
}

/// Snowflake's Intel launcher checks for Rosetta with the system sysctl.
/// This changes the probe subprocess only, never the CLI discovery roots.
pub fn native_cli_probe_path(
    app: AppId,
    directories: &[PathBuf],
) -> Result<std::ffi::OsString, std::env::JoinPathsError> {
    let sysctl = (app == AppId::CortexCode
        && cfg!(all(target_os = "macos", target_arch = "x86_64")))
    .then_some(Path::new("/usr/sbin"));
    std::env::join_paths(sysctl.into_iter().chain(directories.iter().map(PathBuf::as_path)))
}

/// Allow Cursor's bundled runtime to start on Intel Rosetta and Linux x64 guests.
pub const fn cursor_probe_timeout() -> Option<Duration> {
    if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some(Duration::from_secs(45))
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(Duration::from_secs(20))
    } else {
        None
    }
}

pub fn native_cli_entry(app: AppId) -> Option<vw_api_app_identity::AppCatalogEntry> {
    app_catalog::acp_projection::catalog_with_acp().into_iter().map(|app| app.metadata).find(
        |entry| {
            entry.id == app
                && entry.runtime_kinds.contains(&vw_api_app_identity::AppRuntimeKind::AcpAdapter)
        },
    )
}

/// Resolve only the reviewed native executable, never the ACP launch command.
pub fn read_native_cli(
    entry: &vw_api_app_identity::AppCatalogEntry,
    env: &LocalReadEnvironment,
    probe_path: &[PathBuf],
    include_applications: bool,
) -> io::Result<AppReadResponse> {
    read_native_cli_where(entry, env, probe_path, include_applications, |_| true)
}

/// Apply a product identity check to each candidate before starting its version subprocess.
pub fn read_native_cli_where(
    entry: &vw_api_app_identity::AppCatalogEntry,
    env: &LocalReadEnvironment,
    probe_path: &[PathBuf],
    include_applications: bool,
    accepts: impl Fn(&Path) -> bool,
) -> io::Result<AppReadResponse> {
    let paths = native_cli_probe_path(entry.id, probe_path).map_err(io::Error::other)?;
    read_native_cli_with_probe(entry, env, include_applications, accepts, |path| {
        if entry.id == AppId::Junie {
            version::probe_junie_version(path, Duration::from_secs(5), &env.home, &paths)
        } else if let Some(timeout) =
            vendor_probe_timeout(entry.id).or_else(|| copilot_probe_timeout(entry.id))
        {
            version::probe_host_version(path, timeout, &env.home, &paths)
        } else if entry.id == AppId::Cursor
            && let Some(timeout) = cursor_probe_timeout()
        {
            version::probe_host_version(path, timeout, &env.home, &paths)
        } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            // First launch of a large Intel executable can include Rosetta translation.
            let timeout = match entry.id {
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
            version::probe_host_version(path, timeout, &env.home, &paths)
        } else {
            version::probe_host_version(path, PROBE_TIMEOUT, &env.home, &paths)
        }
    })
}

/// Keep root and entry validation identical for products with a reviewed protocol probe.
pub fn read_native_cli_with_probe(
    entry: &vw_api_app_identity::AppCatalogEntry,
    env: &LocalReadEnvironment,
    include_applications: bool,
    accepts: impl Fn(&Path) -> bool,
    probe: impl Fn(&Path) -> io::Result<version::VersionProbe>,
) -> io::Result<AppReadResponse> {
    validate_roots(env)?;
    let Some(command) = entry.cli_command.as_deref() else {
        return Ok(AppReadResponse { installations: vec![], desktop: None });
    };
    if command.is_empty()
        || !command.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || matches!(command, "." | "..")
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid native CLI command"));
    }
    read_cli(entry.id, command, env, include_applications, accepts, probe)
}

fn read_cli(
    app: AppId,
    command: &str,
    env: &LocalReadEnvironment,
    include_applications: bool,
    accepts: impl Fn(&Path) -> bool,
    probe: impl Fn(&Path) -> io::Result<version::VersionProbe>,
) -> io::Result<AppReadResponse> {
    let mut installations = Vec::new();
    for path in cli_entries(app, command, env, include_applications) {
        let path = path?;
        if !accepts(&path) {
            continue;
        }
        let probe = probe(&path)?;
        let entry = path.to_string_lossy().into_owned();
        let is_path_default = installations.is_empty();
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
            real_path: path.canonicalize().ok().map(|p| p.to_string_lossy().into_owned()),
            source: if (app == AppId::Agy && crate::local_agy::owns(&path))
                || (app == AppId::Omp && crate::local_omp::owns(&path))
            {
                AppInstallationSource::System
            } else {
                AppInstallationSource::Unknown
            },
            is_path_default,
            version: probe.version,
            runtime_status: probe.runtime_status,
        });
    }
    let report =
        report::build(installations).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(AppReadResponse { installations: report.installations, desktop: None })
}

#[cfg(all(test, target_os = "macos"))]
#[path = "read_tests.rs"]
mod tests;
