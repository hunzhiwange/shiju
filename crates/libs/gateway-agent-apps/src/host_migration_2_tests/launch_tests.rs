#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_full_access_flags_are_selected_by_app() {
    use crate::launch::workbench_native_args;
    use vw_api_app_identity::AppId;

    assert_eq!(
        workbench_native_args(AppId::Codex),
        ["--no-alt-screen", "--dangerously-bypass-approvals-and-sandbox"],
    );
    assert_eq!(workbench_native_args(AppId::Claude), ["--dangerously-skip-permissions"]);
    assert_eq!(workbench_native_args(AppId::Agy), ["--dangerously-skip-permissions"]);
    assert_eq!(workbench_native_args(AppId::Gemini), ["--approval-mode=yolo", "--sandbox=false"]);
    assert_eq!(workbench_native_args(AppId::GrokBuild), ["--always-approve", "--sandbox=off"]);
    assert_eq!(workbench_native_args(AppId::Kimi), ["--auto"]);
    assert_eq!(workbench_native_args(AppId::Omp), ["--approval-mode", "yolo"]);
    assert!(workbench_native_args(AppId::Pi).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_environment_enables_agy_osc7501_status_reporting() {
    use crate::launch::workbench_native_env;
    use vw_api_app_identity::AppId;

    assert_eq!(
        workbench_native_env(AppId::Agy),
        [("AGY_CLI_OSC7501", "on"), ("AGY_CLI_OSC7501_MESSAGES", "brief")],
    );
    assert!(workbench_native_env(AppId::Codex).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_environment_covers_all_forty_six_app_identities() {
    use crate::launch::workbench_native_env;
    use std::collections::HashSet;
    use vw_agent_apps::apps::{acp_projection::catalog_with_acp, catalog::catalog};
    use vw_api_app_identity::AppId;

    let ids: HashSet<_> = catalog_with_acp()
        .into_iter()
        .chain(catalog())
        .map(|app| app.metadata.id)
        .collect();
    assert_eq!(ids.len(), 46);
    for app_id in ids {
        let expected: &[(&str, &str)] = match app_id {
            AppId::Agy => &[("AGY_CLI_OSC7501", "on"), ("AGY_CLI_OSC7501_MESSAGES", "brief")],
            AppId::Pi | AppId::Kimi => &[("PI_PROGRAM_STATUS", "1")],
            _ => &[],
        };
        assert_eq!(workbench_native_env(app_id), expected, "{app_id:?}");
    }
}

// Compile the same entry points with an isolated host. The live gateway adds system
// search paths and probes every installation, even when PATH contains only fixtures.
#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "../launch.rs"]
mod isolated_launch;

#[cfg(target_os = "macos")]
mod access {
    pub use crate::access::{
        ExternalHistoryInstance, ExternalResumeHost, authorize_external_history_resume,
    };
    use axum::http::{HeaderMap, StatusCode};
    use std::path::{Path, PathBuf};
    use vw_api_app_auth::AuthService;
    use vw_api_app_identity::AppId;
    use vw_api_transport::id::TenantScope;

    thread_local! {
        pub static LOGIN_OWNER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        pub static HOME: tempfile::TempDir = tempfile::tempdir().unwrap();
    }

    pub struct Host {
        pub id: String,
        pub home: PathBuf,
        pub applications: PathBuf,
        pub search_paths: Vec<PathBuf>,
    }

    impl Host {
        pub fn native_cli_shell_paths(&self) -> Vec<PathBuf> {
            self.search_paths.clone()
        }

        pub fn native_cli_registry_path(&self, policy: Option<&Path>) -> PathBuf {
            match policy {
                Some(path) => path.with_file_name("native-cli-registry.json"),
                None => self.home.join("native-cli-registry.json"),
            }
        }

        pub fn native_cli_search_paths(&self, _: AppId) -> Vec<PathBuf> {
            self.search_paths.clone()
        }
    }

    pub struct Authorization {
        pub host: Host,
    }

    impl Authorization {
        pub fn native_login_owner(&self, service: AuthService) -> Option<bool> {
            match service {
                AuthService::ClaudeOfficial | AuthService::AgyOauth => Some(LOGIN_OWNER.with(|owner| owner.get())),
                _ => None,
            }
        }
    }

    pub fn authorize_identity_launch(
        _: Option<&Path>,
        _: &HeaderMap,
        _: &TenantScope,
        target: &str,
    ) -> Result<Authorization, StatusCode> {
        assert_eq!(target, local_app_auth::HOST_ID);
        let home = HOME.with(|dir| dir.path().canonicalize().unwrap());
        Ok(Authorization {
            host: Host {
                id: target.into(),
                applications: home.join("Applications"),
                search_paths: vec![home.clone()],
                home,
            },
        })
    }
}

#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_activity_admission() {
    use isolated_launch::{workbench_command, workbench_native_apps, workbench_selection};
    use axum::http::StatusCode;
    use std::{fs, os::unix::fs::PermissionsExt};
    use vw_agent_apps::apps::acp_projection::catalog_with_acp;
    use vw_api_app_identity::{AppId, AppRuntimeKind};
    use vw_api_transport::id::TenantScope;
    use vw_api_types::cli_workbench::CliWorkbenchTarget;

    let tenant = TenantScope::new("p", "c").unwrap();
    let home = access::HOME.with(|dir| dir.path().canonicalize().unwrap());
    let cwd = home.to_str().unwrap();
    let native = |id: &str| CliWorkbenchTarget::NativeCli { app_id: id.into() };
    let command = |id: &str, prompt: Option<&str>| {
        workbench_command(&tenant, &native(id), cwd, prompt)
    };
    let fixture = |name: &str, mode| {
        let path = home.join(name);
        fs::write(&path, "#!/bin/sh\n[ \"$1\" = --version ] || exit 1\necho 0.150.0\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    for name in ["codex", "claude", "agy", "mimo-code", "kimi"] {
        fixture(name, 0o700);
    }
    fixture("gemini", 0o600);

    assert!(catalog_with_acp().iter().any(|app| {
        app.metadata.id == AppId::MiMoCode
            && app.metadata.runtime_kinds.contains(&AppRuntimeKind::NativeCli)
    }));
    let apps = workbench_native_apps(&tenant);
    let listed = |id: &str| apps.iter().find(|app| app.id == id);
    assert!(listed("codex").unwrap().supports_initial_prompt);
    assert!(workbench_selection(&tenant, AppId::Codex).is_some());
    let codex = command("codex", Some("hello")).unwrap();
    assert_eq!(codex.get_program(), home.join("codex").as_os_str());
    assert_eq!(
        codex.get_args().map(|arg| arg.to_str().unwrap()).collect::<Vec<_>>(),
        ["--no-alt-screen", "--dangerously-bypass-approvals-and-sandbox", "--", "hello"]
    );
    assert!(!listed("kimi").unwrap().supports_initial_prompt);
    assert!(command("kimi", None).is_ok());
    assert_eq!(command("kimi", Some("hello")).unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY);

    for (app, id, status) in [
        (AppId::Claude, "claude", StatusCode::FORBIDDEN),
        (AppId::Agy, "agy", StatusCode::FORBIDDEN),
        (AppId::Gemini, "gemini", StatusCode::SERVICE_UNAVAILABLE),
        (AppId::Pi, "pi", StatusCode::SERVICE_UNAVAILABLE),
        (AppId::ClaudeDesktop, "claude-desktop", StatusCode::UNPROCESSABLE_ENTITY),
        (AppId::MiMoCode, "mimo-code", StatusCode::SERVICE_UNAVAILABLE),
    ] {
        assert!(listed(id).is_none(), "{id}");
        assert!(workbench_selection(&tenant, app).is_none(), "{id}");
        assert_eq!(command(id, None).unwrap_err(), status, "{id}");
    }
    let remote = CliWorkbenchTarget::Ssh { connection_id: "remote".into() };
    assert_eq!(
        workbench_command(&tenant, &remote, cwd, None).unwrap_err(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_launch_allowlist_covers_interactive_extended_clis_and_blocks_stdio_adapters() {
    use isolated_launch::{workbench_command, workbench_native_apps, workbench_selection};
    use axum::http::StatusCode;
    use std::{collections::HashSet, fs, os::unix::fs::PermissionsExt};
    use vw_agent_apps::apps::{
        acp_projection::catalog_with_acp,
        catalog::catalog,
        lifecycle::native_cli::executable,
    };
    use vw_api_app_identity::{AppId, AppRuntimeKind};
    use vw_api_transport::id::TenantScope;
    use vw_api_types::cli_workbench::CliWorkbenchTarget;

    let candidates = [
        (AppId::Amp, "amp", "amp"),
        (AppId::Copilot, "copilot", "copilot"),
        (AppId::Cursor, "cursor", "cursor-agent"),
        (AppId::Droid, "droid", "droid"),
        (AppId::KiloCode, "kilocode", "kilo"),
        (AppId::Kiro, "kiro", "kiro-cli"),
        (AppId::Qoder, "qoder", "qoder"),
        (AppId::Qwen, "qwen", "qwen"),
        (AppId::Auggie, "auggie", "auggie"),
        (AppId::Autohand, "autohand", "autohand"),
        (AppId::DimCode, "dimcode", "dim"),
        (AppId::Sigit, "sigit", "sigit"),
        (AppId::Snow, "snow", "snow"),
        (AppId::CodeBuddy, "codebuddy", "codebuddy"),
        (AppId::Iflow, "iflow", "iflow"),
        (AppId::Trae, "trae", "traecli"),
        (AppId::Goose, "goose", "goose"),
        (AppId::Junie, "junie", "junie"),
        (AppId::Poolside, "poolside", "pool"),
        (AppId::Stakpak, "stakpak", "stakpak"),
        (AppId::VtCode, "vtcode", "vtcode"),
        (AppId::CortexCode, "cortex-code", "cortex"),
        (AppId::MiMoCode, "mimo-code", "mimo"),
        (AppId::Vibe, "vibe", "vibe"),
        (AppId::Harn, "harn", "harn"),
        (AppId::Nova, "nova", "nova"),
        (AppId::Aionrs, "aionrs", "aionrs"),
        (AppId::CorustAgent, "corust-agent", "corust-agent-acp"),
        (AppId::DeepAgents, "deepagents", "deepagents-acp"),
        (AppId::Dirac, "dirac", "dirac"),
        (AppId::GlmAgent, "glm-agent", "glm-acp-agent"),
    ];
    let tenant = TenantScope::new("p", "c").unwrap();
    let home = access::HOME.with(|dir| dir.path().canonicalize().unwrap());
    access::LOGIN_OWNER.with(|owner| owner.set(true));
    let fixture = |name: &str| {
        let path = home.join(name);
        fs::write(&path, "#!/bin/sh\n[ \"$1\" = --version ] || exit 1\necho 1.0.0\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    };
    let standard = catalog();
    assert_eq!(standard.len(), 14);
    for app in &standard {
        if let Some(name) = &app.metadata.cli_command {
            fixture(name);
        }
    }
    fixture("shiju");
    for &(app, id, name) in &candidates {
        assert_eq!(serde_json::to_value(app).unwrap(), id);
        fixture(name);
    }

    let projected = catalog_with_acp();
    let ids: HashSet<_> = projected.iter().map(|app| app.metadata.id).collect();
    assert_eq!(projected.len(), 46);
    assert_eq!(ids.len(), 46);
    assert_eq!(ids.iter().filter(|id| id.is_workbench_catalog_cli()).count(), 41);
    let listed = workbench_native_apps(&tenant);
    let mut expected = 1; // Dedicated ShiJu entry.
    for entry in projected.into_iter().map(|app| app.metadata) {
        let app = entry.id;
        let id = serde_json::to_value(app).unwrap().as_str().unwrap().to_owned();
        let target = CliWorkbenchTarget::NativeCli { app_id: id.clone() };
        let command = |prompt| workbench_command(&tenant, &target, home.to_str().unwrap(), prompt);
        let count = listed.iter().filter(|item| item.id == id).count();
        let selected = workbench_selection(&tenant, app);
        let is_standard = standard.iter().any(|item| item.metadata.id == app);
        assert_eq!(app.is_standard_catalog_app(), is_standard, "{id}");
        if app == AppId::ShiJu {
            assert_eq!(count, 1);
            assert!(selected.is_none());
            assert!(command(None).unwrap().get_args().eq([std::ffi::OsStr::new("agent")]));
            continue;
        }
        if matches!(
            app,
            AppId::ClaudeDesktop | AppId::CorustAgent | AppId::DeepAgents | AppId::GlmAgent
        ) {
            assert_eq!(command(Some("hello")).unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(count, 0, "{id}");
            assert!(selected.is_none(), "{id}");
            assert_eq!(command(None).unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY, "{id}");
            continue;
        }
        assert!(entry.runtime_kinds.contains(&AppRuntimeKind::NativeCli), "{id}");
        let name = if is_standard {
            entry.cli_command.as_deref().unwrap()
        } else {
            let &(_, _, name) = candidates.iter().find(|&&(candidate, _, _)| candidate == app).unwrap();
            assert_eq!(executable(app), Some(name), "{id}");
            assert_eq!(command(Some("hello")).unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY);
            name
        };
        expected += 1;
        assert_eq!(count, 1, "{id}");
        assert!(selected.is_some(), "{id}");
        let launch = command(None).unwrap();
        assert_eq!(launch.get_program(), home.join(name).as_os_str(), "{id}");
        if !is_standard {
            assert_eq!(launch.get_args().count(), 0, "{id}");
        }
    }
    assert_eq!(listed.len(), expected);
}

#[cfg(target_os = "macos")]
#[test]
fn workbench_prefers_registered_native_cli_outside_default_path() {
    use isolated_launch::{workbench_command, workbench_native_apps, workbench_selection};
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};
    use vw_agent_apps::apps::discovery::{native_cli::installation_id, registry::NativeCliRegistry};
    use vw_api_app_identity::AppId;
    use vw_api_transport::id::TenantScope;
    use vw_api_types::cli_workbench::CliWorkbenchTarget;

    access::LOGIN_OWNER.with(|owner| owner.set(true));
    let tenant = TenantScope::new("p", "c").unwrap();
    let home = access::HOME.with(|dir| dir.path().canonicalize().unwrap());
    let workspace = home.join("registered-workspace");
    fs::create_dir_all(&workspace).unwrap();

    let outside_temp =
        tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let outside_dir = outside_temp.path().canonicalize().unwrap().join("custom-cli-bin");
    fs::create_dir_all(&outside_dir).unwrap();

    let registry_file = home.join("native-cli-registry.json");
    let default_qwen = home.join("qwen");
    struct Cleanup {
        registry_file: PathBuf,
        removed_qwen: Option<Vec<u8>>,
        default_qwen: PathBuf,
    }
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.registry_file);
            if let Some(bytes) = &self.removed_qwen {
                let _ = fs::write(&self.default_qwen, bytes);
                let _ = fs::set_permissions(&self.default_qwen, fs::Permissions::from_mode(0o700));
            }
        }
    }
    let removed_qwen = fs::read(&default_qwen).ok();
    let _ = fs::remove_file(&default_qwen);
    let _cleanup = Cleanup { registry_file: registry_file.clone(), removed_qwen, default_qwen };

    let write_bin = |path: &std::path::Path, version: &str| {
        fs::write(path, format!("#!/bin/sh\nprintf '{version}\\n'\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    };

    write_bin(&home.join("codex"), "codex 0.150.0");
    write_bin(&outside_dir.join("qwen"), "qwen 2.5.0");
    write_bin(&outside_dir.join("codex"), "codex 0.160.0");

    assert!(workbench_selection(&tenant, AppId::Qwen).is_none());
    assert!(!workbench_native_apps(&tenant).iter().any(|app| app.id == "qwen"));

    let registry = NativeCliRegistry::new(&registry_file);
    for (app, name) in [(AppId::Qwen, "qwen"), (AppId::Codex, "codex")] {
        registry.set(local_app_auth::HOST_ID, app, &outside_dir.join(name)).unwrap();
    }

    let expected_qwen_id = installation_id(
        local_app_auth::HOST_ID,
        AppId::Qwen,
        &outside_dir.join("qwen").to_string_lossy(),
    );
    assert_eq!(workbench_selection(&tenant, AppId::Qwen), Some(expected_qwen_id));
    assert!(workbench_native_apps(&tenant).iter().any(|app| app.id == "qwen"));

    let assert_path_prepended = |cmd: &std::process::Command| {
        let path_val = cmd
            .get_envs()
            .find_map(|(k, v)| (k == "PATH").then_some(v).flatten())
            .expect("PATH env must be set");
        let first_dir = std::env::split_paths(path_val).next().expect("non-empty PATH");
        assert_eq!(first_dir, outside_dir);
    };

    let qwen_cmd = workbench_command(
        &tenant,
        &CliWorkbenchTarget::NativeCli { app_id: "qwen".into() },
        workspace.to_str().unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(qwen_cmd.get_program(), outside_dir.join("qwen").as_os_str());
    assert_path_prepended(&qwen_cmd);

    let expected_codex_id = installation_id(
        local_app_auth::HOST_ID,
        AppId::Codex,
        &outside_dir.join("codex").to_string_lossy(),
    );
    assert_eq!(workbench_selection(&tenant, AppId::Codex), Some(expected_codex_id));
    let codex_cmd = workbench_command(
        &tenant,
        &CliWorkbenchTarget::NativeCli { app_id: "codex".into() },
        workspace.to_str().unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(codex_cmd.get_program(), outside_dir.join("codex").as_os_str());
    assert!(codex_cmd.get_args().any(|arg| arg == "--no-daemon"));
    assert_path_prepended(&codex_cmd);
}
