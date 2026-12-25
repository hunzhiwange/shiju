use app_lifecycle::{
    native_cli::{self, InstallEnvironment},
    update,
};
use vw_api_app_identity::{
    AppId, AppInstallation, AppInstallationEnvironment, AppInstallationId, AppInstallationReport,
    AppInstallationRuntimeStatus, AppInstallationSource,
};

#[test]
fn native_cli_windows_official_recipes_and_executables_cover_reviewed_catalog() {
    assert_eq!(native_cli::executable(AppId::Cursor), Some("cursor-agent"));
    assert_eq!(native_cli::executable(AppId::CorustAgent), Some("corust-agent-acp"));
    assert_eq!(native_cli::executable(AppId::ClaudeDesktop), None);

    let codex =
        native_cli::official_install_command(AppId::Codex, InstallEnvironment::Windows).unwrap();
    assert_eq!(codex.program, "npm");
    assert_eq!(codex.args, ["i", "-g", "@openai/codex@latest"]);

    let vibe =
        native_cli::official_install_command(AppId::Vibe, InstallEnvironment::Windows).unwrap();
    assert_eq!(vibe.program, "uv");
    assert_eq!(vibe.args, ["tool", "install", "mistral-vibe"]);

    let cursor =
        native_cli::official_install_command(AppId::Cursor, InstallEnvironment::Windows).unwrap();
    assert_eq!(cursor.program, "powershell");

    for unsupported in
        [AppId::ClaudeDesktop, AppId::ShiJu, AppId::Aionrs, AppId::CorustAgent, AppId::Poolside]
    {
        assert!(
            native_cli::official_install_command(unsupported, InstallEnvironment::Windows)
                .is_none()
        );
    }
}

#[test]
fn native_cli_windows_update_plan_uses_powershell_uv_and_npm_companions() {
    let cursor_inst = AppInstallation {
        id: AppInstallationId("win-cursor".into()),
        app_id: AppId::Cursor,
        target_host_id: "windows".into(),
        environment: AppInstallationEnvironment::Windows,
        path: r"C:\Users\dev\.local\bin\cursor-agent.exe".into(),
        real_path: Some(r"C:\Users\dev\.local\bin\cursor-agent.exe".into()),
        source: AppInstallationSource::Native,
        is_path_default: true,
        version: Some("1.0.0".into()),
        runtime_status: AppInstallationRuntimeStatus::Runnable,
    };
    let report = AppInstallationReport { installations: vec![cursor_inst.clone()] };
    assert!(update::plan(&report, &cursor_inst.id, &[]).is_err());
    let ps = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".to_owned();
    let cursor_plan = update::plan(&report, &cursor_inst.id, std::slice::from_ref(&ps)).unwrap();
    assert_eq!(
        cursor_plan.command.program,
        "C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe"
    );

    let vibe_inst = AppInstallation {
        id: AppInstallationId("win-vibe".into()),
        app_id: AppId::Vibe,
        target_host_id: "windows".into(),
        environment: AppInstallationEnvironment::Windows,
        path: r"C:\Users\dev\.local\bin\vibe.exe".into(),
        real_path: Some(
            r"C:\Users\dev\AppData\Roaming\uv\tools\mistral-vibe\Scripts\vibe.exe".into(),
        ),
        source: AppInstallationSource::Native,
        is_path_default: true,
        version: Some("0.5.0".into()),
        runtime_status: AppInstallationRuntimeStatus::Runnable,
    };
    let vibe_report = AppInstallationReport { installations: vec![vibe_inst.clone()] };
    let uv = r"C:\Users\dev\.local\bin\uv.exe".to_owned();
    let vibe_plan = update::plan(&vibe_report, &vibe_inst.id, &[uv]).unwrap();
    assert_eq!(vibe_plan.command.program, "C:/Users/dev/.local/bin/uv.exe");
    assert_eq!(vibe_plan.command.args, ["tool", "upgrade", "mistral-vibe"]);

    let codex_inst = AppInstallation {
        id: AppInstallationId("win-codex".into()),
        app_id: AppId::Codex,
        target_host_id: "windows".into(),
        environment: AppInstallationEnvironment::Windows,
        path: r"C:\Users\dev\AppData\Roaming\npm\codex.cmd".into(),
        real_path: Some(
            r"C:\Users\dev\AppData\Roaming\npm\node_modules\@openai\codex\bin\codex.js".into(),
        ),
        source: AppInstallationSource::System,
        is_path_default: true,
        version: Some("1.0.0".into()),
        runtime_status: AppInstallationRuntimeStatus::Runnable,
    };
    let codex_report = AppInstallationReport { installations: vec![codex_inst.clone()] };
    let npm = r"C:\Users\dev\AppData\Roaming\npm\npm.cmd".to_owned();
    let codex_plan = update::plan(&codex_report, &codex_inst.id, &[npm]).unwrap();
    assert_eq!(codex_plan.command.program, "C:/Users/dev/AppData/Roaming/npm/npm.cmd");
    assert_eq!(codex_plan.command.args, ["i", "-g", "@openai/codex@latest"]);
}

#[tokio::test]
async fn native_cli_windows_coordinator_reserves_projected_products() {
    app_lifecycle::coordinator::ToolLifecycleCoordinator
        .run(vec![AppId::Qwen], || Ok(()))
        .await
        .unwrap();
}

#[cfg(windows)]
mod host {
    use super::*;
    use crate::local::{self, HostExecutionEnvironment};
    use app_discovery::{native_cli::LocalReadEnvironment, registry::NativeCliRegistry};
    use config_runtime_paths::windows_private_dir::{PrivateTempDir, create_or_verify};
    use vw_api_app_operations::{AppActionPreviewRequest, AppActionTarget, AppLifecycleAction};

    fn fixture() -> (PrivateTempDir, LocalReadEnvironment, HostExecutionEnvironment) {
        let root = PrivateTempDir::new_in(&std::env::temp_dir(), "native-cli-").unwrap();
        let home = root.path().join("home");
        let shell_bin = home.join("shell-bin");
        let tools_bin = home.join("tools-bin");
        create_or_verify(&home).unwrap();
        create_or_verify(&shell_bin).unwrap();
        create_or_verify(&tools_bin).unwrap();
        let env = LocalReadEnvironment {
            host_id: "windows".into(),
            home: home.clone(),
            search_paths: vec![shell_bin.clone(), tools_bin],
            applications: home,
        };
        let exec =
            HostExecutionEnvironment::new(vec![shell_bin], root.path().join("registry.json"));
        (root, env, exec)
    }

    fn install_env_request(app_id: AppId) -> AppActionPreviewRequest {
        AppActionPreviewRequest {
            app_id,
            action: AppLifecycleAction::Install,
            target: AppActionTarget::Environment {
                environment: AppInstallationEnvironment::Windows,
            },
        }
    }

    #[test]
    fn native_cli_windows_registers_and_installs_in_real_home() {
        let (_root, env, exec) = fixture();
        let custom = env.home.join("custom");
        create_or_verify(&custom).unwrap();
        let claude = custom.join("claude.cmd");
        std::fs::write(&claude, "@echo off\r\necho claude 2.1.0\r\n").unwrap();
        let status =
            local::register_native_cli(AppId::Claude, &env, &exec, Some(custom.to_str().unwrap()))
                .unwrap();
        assert_eq!(status.installations[0].version.as_deref(), Some("2.1.0"));
        assert!(!status.installations[0].is_path_default);
        assert_eq!(
            NativeCliRegistry::new(&exec.registry_path).get(&env.host_id, AppId::Claude).unwrap(),
            Some(claude)
        );
    }

    #[test]
    fn native_cli_windows_rejects_unsupported_and_fixed_version_targets() {
        let (_root, env, exec) = fixture();
        for app in [AppId::ShiJu, AppId::Poolside, AppId::ClaudeDesktop, AppId::Aionrs] {
            assert!(local::preview(install_env_request(app), &env, &exec).is_err());
        }
        assert!(
            local::preview(
                AppActionPreviewRequest {
                    app_id: AppId::Codex,
                    action: AppLifecycleAction::Install,
                    target: AppActionTarget::NativeCliVersion {
                        version: "0.175.0".into(),
                        installation_id: None,
                    },
                },
                &env,
                &exec,
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn native_cli_windows_process_cancel_waits_for_job_shutdown() {
        use app_lifecycle::operations::{Operation, Phase};
        let (_root, env, _exec) = fixture();
        let marker = env.home.join("started");
        let op = Operation::new();
        let home = env.home.clone();
        op.start(vec![AppId::Codex], move || {
            let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
            let mut cmd = local::process::isolated(&system.join("System32/cmd.exe"), &home, &[])?;
            cmd.args([
                "/d",
                "/c",
                "echo ready>started & ping -n 30 127.0.0.1 >nul & echo leaked>escaped",
            ]);
            local::process::execute(cmd, true, false).map(|_| ())
        })
        .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            while !marker.exists() {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let progress = op.cancel_and_wait().await;
        assert_eq!(progress.phase, Phase::Terminal);
        assert_eq!(progress.status, vw_api_types::task::TaskStatus::Cancelled);
        assert!(!env.home.join("escaped").exists());
    }
}
