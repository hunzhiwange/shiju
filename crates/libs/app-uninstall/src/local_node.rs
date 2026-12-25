use app_discovery::{read::LocalReadEnvironment, version::probe_local_version};
use app_versions::node::{self, NodeRequirement};
use std::{path::Path, time::Duration};
use vw_api_app_identity::{AppInstallation, AppInstallationEnvironment, AppInstallationSource};

pub(super) fn check(
    installation: &AppInstallation,
    env: &LocalReadEnvironment,
) -> Result<(), String> {
    check_at(installation, env, "https://registry.npmjs.org/")
}

fn needs_node_check(installation: &AppInstallation) -> bool {
    !matches!(installation.environment, AppInstallationEnvironment::Wsl { .. })
        && !matches!(
            installation.source,
            AppInstallationSource::Bun
                | AppInstallationSource::Homebrew
                | AppInstallationSource::Native
        )
        && installation
            .real_path
            .as_deref()
            .unwrap_or(&installation.path)
            .replace('\\', "/")
            .contains("/node_modules/")
}

pub(super) fn check_at(
    installation: &AppInstallation,
    env: &LocalReadEnvironment,
    registry: &str,
) -> Result<(), String> {
    if !needs_node_check(installation) {
        return Ok(());
    }
    let run_check = || -> Result<NodeRequirement, String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| "Node preflight runtime unavailable")?;
        let fallback = env
            .search_paths
            .iter()
            .map(|dir| dir.join("node"))
            .find(|candidate| candidate.is_file())
            .and_then(|path| path.into_os_string().into_string().ok());
        runtime.block_on(async {
            let client = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| "Node metadata transport unavailable")?;
            let requirement = node::update_node_gap_at(
                &client,
                installation,
                "latest",
                |inst| {
                    let path = node::node_candidate(inst, fallback.as_deref(), |p| {
                        Path::new(p).is_file()
                    })?;
                    probe_local_version(Path::new(&path), Duration::from_secs(5)).ok()?.version
                },
                registry,
            )
            .await;
            Ok(requirement)
        })
    };
    let requirement = if tokio::runtime::Handle::try_current().is_ok() {
        std::thread::scope(|scope| {
            scope
                .spawn(run_check)
                .join()
                .map_err(|_| "Node preflight worker panicked".to_owned())?
        })?
    } else {
        run_check()?
    };
    if matches!(requirement, NodeRequirement::Gap { .. }) {
        return Err("Node version does not satisfy update requirement".into());
    }
    Ok(())
}
