use super::*;
use sha2::{Digest, Sha256};
use vw_api_app_identity::AppInstallationId;

pub(super) const OFFICIAL_UPDATER_REQUIRED: &str =
    "ShiJu CLI changes require the official host updater";
pub(super) use app_self_update::OFFICIAL_RELEASE_API;
const RELEASES_PAGE: &str = "https://github.com/hunzhiwange/shiju/releases/latest";
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
// A cold launch can translate a full Intel release before shiju handles --version.
const HOST_VERSION_TIMEOUT: Duration = if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    Duration::from_secs(45)
} else {
    PROBE_TIMEOUT
};

pub(in crate::local) async fn releases(
    client: &reqwest::Client,
    endpoint: &str,
) -> Result<Vec<String>, UnknownReason> {
    let release = app_self_update::fetch_shiju_cli_release(client, endpoint)
        .await
        .map_err(|error| match error.downcast_ref::<reqwest::Error>() {
            Some(error) if !error.is_decode() => UnknownReason::Network,
            _ => UnknownReason::InvalidMetadata,
        })?
        .ok_or(UnknownReason::NoSuitableRelease)?;
    Ok(vec![release.version().to_string()])
}

pub(in crate::local) fn status(
    entry: AppCatalogEntry,
    env: &LocalReadEnvironment,
    executable: std::io::Result<PathBuf>,
) -> Result<NativeCliStatus, String> {
    let installation = match executable {
        Ok(path) => observe(env, &path)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err("Employee ACP host executable unavailable".into()),
    };
    let environment = local_environment();
    let open_releases = || {
        let command =
            if environment == AppInstallationEnvironment::Macos { "open" } else { "xdg-open" };
        app_lifecycle::manual_commands::posix_argv(command, &[RELEASES_PAGE.into()])
    };
    let manual_guidance = if let Some(inst) = installation.as_ref() {
        let command = match inst.source {
            AppInstallationSource::Homebrew => "brew upgrade hunzhiwange/tap/shiju".into(),
            AppInstallationSource::Native
                if Path::new(&inst.path) == env.home.join(".cargo/bin/shiju")
                    && inst.real_path.as_ref().is_some_and(|real| {
                        version::employee_host_has_official_updater(
                            Path::new(real),
                            PROBE_TIMEOUT,
                            &env.home,
                        )
                    }) =>
            {
                // The official cargo-dist installer uses CARGO_HOME. Use the bound
                // executable for the default install when its updater is available.
                app_lifecycle::manual_commands::posix_argv(&inst.path, &["update".into()])
            }
            _ => open_releases(),
        };
        NativeCliManualGuidance {
            installation_id: Some(inst.id.clone()),
            action: AppLifecycleAction::Update,
            source: inst.source,
            command: Some(command),
        }
    } else {
        NativeCliManualGuidance {
            installation_id: None,
            action: AppLifecycleAction::Install,
            source: AppInstallationSource::Native,
            command: Some(open_releases()),
        }
    };
    Ok(NativeCliStatus {
        entry,
        workbench_installation: None,
        installations: installation.into_iter().collect(),
        managed_installation: None,
        environment,
        version_mode: NativeCliVersionMode::InPlace,
        can_install: false,
        can_update: false,
        manual_guidance: vec![manual_guidance],
    })
}

fn observe(env: &LocalReadEnvironment, path: &Path) -> Result<Option<AppInstallation>, String> {
    let Some(path) = path.is_absolute().then_some(path) else {
        return Err("Employee ACP host path is not absolute".into());
    };
    let real = match path.canonicalize() {
        Ok(real) if real.is_file() => real,
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Employee ACP host path unavailable".into()),
    };
    let probe = version::probe_employee_host_version(&real, HOST_VERSION_TIMEOUT, &env.home)
        .map_err(|_| "Employee ACP host version probe failed")?;
    let Some(version) = probe.version else { return Ok(None) };
    let path = path.to_str().ok_or("Employee ACP host path is not UTF-8")?;
    let real = real.to_str().ok_or("Employee ACP host path is not UTF-8")?;
    let key = format!("{}:{}:{real}", env.host_id.len(), env.host_id);
    let source = if real.starts_with("/opt/homebrew/Cellar/shiju/")
        || real.starts_with("/usr/local/Cellar/shiju/")
    {
        AppInstallationSource::Homebrew
    } else if real == "/usr/bin/shiju" {
        AppInstallationSource::System
    } else {
        AppInstallationSource::Native
    };
    Ok(Some(AppInstallation {
        id: AppInstallationId(format!("shiju-host-{}", hex::encode(Sha256::digest(key)))),
        app_id: AppId::ShiJu,
        target_host_id: env.host_id.clone(),
        environment: local_environment(),
        path: path.into(),
        real_path: Some(real.into()),
        source,
        is_path_default: false,
        version: Some(version),
        runtime_status: probe.runtime_status,
    }))
}
