//! Execution metadata for application routes authenticated by the ShiJu Gateway.
use super::*;
use vw_api_app_identity::AppId;

#[cfg(target_os = "macos")]
#[path = "gateway_execution/native_cli.rs"]
mod native_cli;

impl Host {
    /// Resolve CLI executables in the authenticated execution host's environment.
    pub fn native_cli_search_paths(&self, app: AppId) -> Vec<PathBuf> {
        #[cfg(target_os = "macos")]
        if self.dynamic_cli_environment {
            use vw_agent_apps::apps::{acp_projection::catalog_with_acp, lifecycle::native_cli as recipes};

            let tool = recipes::HostPlatform::current()
                .and_then(|platform| recipes::registered(app, platform))
                .map(|recipe| recipe.executable.to_owned())
                .or_else(|| {
                    catalog_with_acp()
                        .into_iter()
                        .find(|entry| entry.metadata.id == app)
                        .and_then(|entry| entry.metadata.cli_command)
                })
                .unwrap_or_default();
            return native_cli::search_paths(self, &tool);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = app;
        self.search_paths.clone()
    }

    #[cfg(windows)]
    pub fn native_cli_prefix(&self) -> Option<PathBuf> {
        if self.dynamic_cli_environment {
            let prefix = agent_paths::paths().config.join("apps/native-cli");
            config_runtime_paths::windows_private_dir::create_or_verify(&prefix).ok()?;
            return Some(prefix);
        }
        self.lifecycle.as_ref().map(|paths| paths.prefix.clone())
    }

    pub fn native_cli_lifecycle(&self) -> Option<Lifecycle> {
        #[cfg(target_os = "macos")]
        if self.dynamic_cli_environment {
            let npm = native_cli::search_paths(self, "node")
                .into_iter()
                .find(|path| path.join("npm").is_file() && path.join("node").is_file())?
                .join("npm");
            return Some(Lifecycle { prefix: agent_paths::paths().config.join("apps"), npm });
        }
        #[cfg(windows)]
        if self.dynamic_cli_environment {
            let prefix = self.native_cli_prefix()?;
            let npm = self.search_paths.iter()
                .find(|dir| {
                    let bin = dir.join("node_modules/npm/bin");
                    config_runtime_paths::windows_private_dir::DirectoryGuard::open(&bin).is_ok()
                        && dir.join("node.exe").is_file()
                        && dir.join("npm.cmd").is_file()
                        && bin.join("npm-cli.js").is_file()
                })?
                .join("npm.cmd");
            return Some(Lifecycle { prefix, npm });
        }
        self.lifecycle.clone()
    }
}

pub(super) fn gateway_host(tenant: &TenantScope) -> Result<Host, StatusCode> {
    let paths = agent_paths::paths();
    let home = paths.home.clone();
    let scope = serde_json::to_vec(&(tenant.platform_id().as_ref(), tenant.company_id().as_ref()))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let legacy = local_app_auth::auth_policy_path(
        &home,
        tenant.platform_id().as_ref(),
        tenant.company_id().as_ref(),
    )
    .with_file_name("auth-credentials");
    let root = if legacy.is_dir() {
        legacy
    } else {
        paths.data.join("apps").join(hex::encode(Sha256::digest(scope)))
    };
    for directory in [
        &root,
        &paths.config.join("apps"),
    ] {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(directory)
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        }
        #[cfg(not(unix))]
        std::fs::create_dir_all(directory).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    }
    #[cfg(windows)]
    let mut search_paths = vw_agent_apps::apps::discovery::windows::host_directories();
    #[cfg(not(windows))]
    let mut search_paths: Vec<_> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).filter(|p| p.is_absolute()).collect())
        .unwrap_or_default();
    for p in [
        paths.bin.clone(),
        home.join(".local/bin"),
        home.join(".cargo/bin"),
        home.join(".bun/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        home.join("n/bin"),
        home.join(".opencode/bin"),
        paths.config.join("apps/bin"),
    ] {
        if p.is_absolute() && !search_paths.contains(&p) {
            search_paths.push(p);
        }
    }
    #[cfg(windows)]
    search_paths.retain(|path| vw_agent_apps::apps::discovery::windows::local_path(path));
    let lifecycle = search_paths
        .iter()
        .map(|p| p.join(if cfg!(windows) { "npm.cmd" } else { "npm" }))
        .find(|p| p.is_file())
        .map(|npm| Lifecycle { prefix: paths.config.join("apps"), npm });
    let applications = if cfg!(target_os = "macos") {
        PathBuf::from("/Applications")
    } else {
        home.join(".local/share/applications")
    };
    Ok(Host {
        #[cfg(any(windows, target_os = "macos"))]
        dynamic_cli_environment: true,
        id: local_app_auth::HOST_ID.into(),
        online: true,
        binding: Binding::Local,
        applications,
        search_paths,
        lifecycle,
        home: home.clone(),
        credential_root: Some(root.clone()),
        _legacy_data_backup_root: (),
        _legacy_data_location_roots: (),
        _legacy_data_migration_root: (),
        _legacy_data_migration_sources: (),
        external_session_instances: native_instances(&home),
        _legacy_skills_root: (),
        _legacy_skill_install_files: (),
        pi_directory: None,
        github_enterprise_authorities: Vec::new(),
        native_login_owners: Vec::new(),
    })
}

fn native_instances(home: &Path) -> Vec<ExternalHistoryInstance> {
    use vw_api_external_session::SessionProvider::*;
    [
        (Claude, ".claude"),
        (Codex, ".codex"),
        (Gemini, ".gemini"),
        (Opencode, ".local/share/opencode"),
        (Hermes, ".hermes"),
        (Pi, ".pi/agent"),
        (Openclaw, ".openclaw"),
        (Grokbuild, ".grok"),
        (Kimi, ".kimi"),
        (Omp, ".omp/agent"),
        (Mcode, ".minimax"),
        (Dsh, ".dsh"),
    ]
    .into_iter()
    .filter_map(|(provider, relative)| {
        let root = home.join(relative);
        root.is_dir().then_some(ExternalHistoryInstance {
            instance_id: "default".into(),
            provider,
            root,
            resume: None,
        })
    })
    .collect()
}
