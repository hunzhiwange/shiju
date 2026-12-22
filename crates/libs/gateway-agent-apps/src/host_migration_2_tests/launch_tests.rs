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
    assert_eq!(workbench_native_env(AppId::Hermes), [("HERMES_YOLO_MODE", "1")]);
    assert_eq!(workbench_native_env(AppId::OpenCode), [("OPENCODE_PERMISSION", r#"{"*":"allow"}"#)]);
    assert!(workbench_native_env(AppId::Codex).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_environment_covers_all_standard_cli_contracts() {
    use std::collections::HashSet;
    use crate::launch::workbench_native_env;
    use vw_agent_apps::apps::catalog::catalog;
    use vw_api_app_identity::{AppId, AppRuntimeKind};

    let native_ids: Vec<AppId> = catalog()
        .into_iter()
        .filter(|app| app.metadata.runtime_kinds.contains(&AppRuntimeKind::NativeCli))
        .map(|app| app.metadata.id)
        .collect();
    assert_eq!(native_ids.len(), 13);
    assert_eq!(native_ids.iter().copied().collect::<HashSet<_>>().len(), 13);
    assert!(!native_ids.contains(&AppId::ClaudeDesktop));

    for app_id in native_ids {
        let expected: &[(&str, &str)] = match app_id {
            AppId::Agy => &[("AGY_CLI_OSC7501", "on"), ("AGY_CLI_OSC7501_MESSAGES", "brief")],
            AppId::Hermes => &[("HERMES_YOLO_MODE", "1")],
            AppId::OpenCode => &[("OPENCODE_PERMISSION", r#"{"*":"allow"}"#)],
            AppId::Pi | AppId::Kimi => &[("PI_PROGRAM_STATUS", "1")],
            AppId::Claude
            | AppId::Codex
            | AppId::Gemini
            | AppId::GrokBuild
            | AppId::Omp
            | AppId::OpenClaw
            | AppId::Mcode
            | AppId::Dsh => &[],
            other => panic!("unexpected non-standard NativeCli entry in catalog(): {other:?}"),
        };
        assert_eq!(
            workbench_native_env(app_id),
            expected,
            "workbench_native_env contract mismatch for {app_id:?}",
        );
    }

    for non_native in [AppId::ClaudeDesktop, AppId::MiMoCode, AppId::ShiJu] {
        assert!(
            workbench_native_env(non_native).is_empty(),
            "non-standard or desktop app {non_native:?} must not receive workbench native env",
        );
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
        pub static HOME: tempfile::TempDir = tempfile::tempdir().unwrap();
    }

    pub struct Host {
        pub id: String,
        pub home: PathBuf,
        pub applications: PathBuf,
        pub search_paths: Vec<PathBuf>,
    }

    impl Host {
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
                AuthService::ClaudeOfficial | AuthService::AgyOauth => Some(false),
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
        (AppId::MiMoCode, "mimo-code", StatusCode::UNPROCESSABLE_ENTITY),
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
fn cli_workbench_native_manifest_candidates_admission() {
    use vw_api_app_identity::AppId;

    assert_restricted_native_candidates(&[
        (AppId::Amp, "amp", "amp"),
        (AppId::Copilot, "copilot", "copilot"),
        (AppId::Cursor, "cursor", "cursor-agent"),
        (AppId::Droid, "droid", "droid"),
        (AppId::KiloCode, "kilocode", "kilo"),
        (AppId::Kiro, "kiro", "kiro-cli"),
        (AppId::Qoder, "qoder", "qoder"),
        (AppId::Qwen, "qwen", "qwen"),
    ]);
}

#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_commands_admission() {
    use vw_api_app_identity::AppId;

    assert_restricted_native_candidates(&[
        (AppId::Auggie, "auggie", "auggie"),
        (AppId::Autohand, "autohand", "autohand"),
        (AppId::DimCode, "dimcode", "dim"),
        (AppId::Sigit, "sigit", "sigit"),
        (AppId::Snow, "snow", "snow"),
        (AppId::CodeBuddy, "codebuddy", "codebuddy"),
        (AppId::Iflow, "iflow", "iflow"),
        (AppId::Trae, "trae", "traecli"),
    ]);
}

#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_binaries_admission() {
    use vw_api_app_identity::AppId;

    assert_restricted_native_candidates(&[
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
    ]);
}

#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_adapters_admission() {
    use vw_api_app_identity::AppId;

    assert_restricted_native_candidates(&[
        (AppId::Aionrs, "aionrs", "aionrs"),
        (AppId::CorustAgent, "corust-agent", "corust-agent-acp"),
        (AppId::DeepAgents, "deepagents", "deepagents-acp"),
        (AppId::Dirac, "dirac", "dirac"),
        (AppId::GlmAgent, "glm-agent", "glm-acp-agent"),
    ]);
}

#[cfg(target_os = "macos")]
fn assert_restricted_native_candidates(candidates: &[(vw_api_app_identity::AppId, &str, &str)]) {
    use isolated_launch::{workbench_command, workbench_native_apps, workbench_selection};
    use axum::http::StatusCode;
    use std::{fs, os::unix::fs::PermissionsExt};
    use vw_agent_apps::apps::acp_projection::catalog_with_acp;
    use vw_api_app_identity::AppRuntimeKind;
    use vw_api_transport::id::TenantScope;
    use vw_api_types::cli_workbench::CliWorkbenchTarget;

    let tenant = TenantScope::new("p", "c").unwrap();
    let home = access::HOME.with(|dir| dir.path().canonicalize().unwrap());
    for &(_, _, name) in candidates {
        let path = home.join(name);
        fs::write(&path, "#!/bin/sh\n[ \"$1\" = --version ] || exit 1\necho 1.0.0\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    let projected = catalog_with_acp();
    let listed = workbench_native_apps(&tenant);
    for &(app, id, _) in candidates {
        assert_eq!(serde_json::to_value(app).unwrap(), id, "{id}");
        assert!(projected.iter().any(|entry| {
            entry.metadata.id == app
                && entry.metadata.runtime_kinds.contains(&AppRuntimeKind::NativeCli)
        }), "{id}");
        assert!(!listed.iter().any(|entry| entry.id == id), "{id}");
        assert!(workbench_selection(&tenant, app).is_none(), "{id}");
        let target = CliWorkbenchTarget::NativeCli { app_id: id.into() };
        for prompt in [None, Some("hello")] {
            assert_eq!(
                workbench_command(&tenant, &target, home.to_str().unwrap(), prompt).unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
                "{id} {prompt:?}",
            );
        }
    }
}
