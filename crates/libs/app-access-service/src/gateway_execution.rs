use super::*;
use vw_api_app_identity::AppId;

#[cfg(target_os = "macos")]
#[path = "gateway_execution/native_cli.rs"]
mod native_cli;

impl Host {
    pub fn native_cli_shell_paths(&self) -> Vec<PathBuf> {
        #[cfg(target_os = "macos")]
        if self.dynamic_cli_environment {
            return native_cli::shell_paths(self);
        }
        self.search_paths.clone()
    }

    pub fn native_cli_registry_path(&self, policy: Option<&Path>) -> PathBuf {
        match policy {
            Some(path) => path.with_file_name("native-cli-registry.json"),
            None => agent_paths::paths().config.join("native-cli-registry.json"),
        }
    }

    pub fn native_cli_search_paths(&self, app: AppId) -> Vec<PathBuf> {
        #[cfg(target_os = "macos")]
        if self.dynamic_cli_environment {
            let tool =
                vw_agent_apps::apps::lifecycle::native_cli::executable(app).unwrap_or_default();
            return native_cli::search_paths(self, tool);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = app;
        self.search_paths.clone()
    }
}

pub(super) fn is_legacy_managed_apps_path(path: &Path) -> bool {
    if path.components().any(|part| part.as_os_str().eq_ignore_ascii_case("acp-runtime")) {
        return true;
    }
    if path == agent_paths::paths().config.join("apps/bin") {
        return true;
    }
    let Some(bin) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let Some(apps_dir) = path.parent() else {
        return false;
    };
    let Some(owner_dir) = apps_dir.parent().and_then(Path::file_name).and_then(|s| s.to_str())
    else {
        return false;
    };
    bin == "bin"
        && apps_dir.file_name().and_then(|s| s.to_str()) == Some("apps")
        && matches!(owner_dir, ".shiju-harness" | ".shiju-harness-dev" | "shiju" | "shiju-dev")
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
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&root)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(&root).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    #[cfg(windows)]
    let mut search_paths = vw_agent_apps::apps::discovery::windows::host_directories();
    #[cfg(not(windows))]
    let mut search_paths: Vec<_> = std::env::var_os("PATH")
        .map(|p| {
            std::env::split_paths(&p)
                .filter(|p| p.is_absolute() && !is_legacy_managed_apps_path(p))
                .collect()
        })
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
    ] {
        if p.is_absolute() && !search_paths.contains(&p) {
            search_paths.push(p);
        }
    }
    #[cfg(windows)]
    search_paths.retain(|path| {
        vw_agent_apps::apps::discovery::windows::local_path(path)
            && !is_legacy_managed_apps_path(path)
    });
    search_paths.truncate(64);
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
        _legacy_lifecycle: (),
        home: home.clone(),
        credential_root: Some(root),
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
