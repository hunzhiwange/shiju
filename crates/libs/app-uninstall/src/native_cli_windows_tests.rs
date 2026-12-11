use app_lifecycle::native_cli::{self, HostPlatform::*};
use vw_api_app_identity::AppId;

#[test]
fn native_cli_windows_uses_only_reviewed_packages_and_architectures() {
    for platform in [WindowsX64, WindowsArm64] {
        let argv = native_cli::npm_install_args(AppId::Codex, platform, "0.175.0").unwrap();
        assert_eq!(argv[2], "@openai/codex@0.175.0");
        assert!(argv.contains(&"--ignore-scripts=true".to_owned()));
        assert!(native_cli::npm_install_args(AppId::Codex, platform, "latest").is_err());
        assert!(native_cli::npm_source(AppId::Aionrs, platform).is_none());
        assert!(native_cli::npm_source(AppId::ShiJu, platform).is_none());
    }
    assert!(native_cli::npm_source(AppId::DimCode, WindowsX64).is_some());
    assert!(native_cli::npm_source(AppId::DimCode, WindowsArm64).is_none());
}

use super::native_cli_windows_contract::*;
use vw_api_app_identity::{AppInstallationEnvironment, AppInstallationId};
use vw_api_app_operations::{AppActionPreviewRequest, AppActionTarget, AppLifecycleAction};

#[test]
fn native_cli_windows_package_entry_must_stay_in_exact_package() {
    for path in
        ["../cli", "a/../../cli", "C:/foreign", "//server/tool", "x:stream", r"..\x", "a./x"]
    {
        let manifest = serde_json::json!({"name":"@openai/codex","bin":{"codex":path}});
        assert!(package_bin(&manifest, "@openai/codex", "codex").is_none());
    }
    let manifest = serde_json::json!({"name":"@openai/codex","bin":{"codex":"./bin/codex.js"}});
    assert!(package_bin(&manifest, "@openai/codex", "codex").is_some());
    assert!(package_bin(&manifest, "other", "codex").is_none());
}

#[test]
fn native_cli_windows_rejects_cross_environment_and_stale_targets() {
    let mut request = AppActionPreviewRequest {
        app_id: AppId::Codex,
        action: AppLifecycleAction::Install,
        target: AppActionTarget::Environment {
            environment: AppInstallationEnvironment::Wsl { distribution: "Ubuntu".into() },
        },
    };
    assert!(selection(&request, None, WindowsX64, &[]).is_err());
    request.action = AppLifecycleAction::Update;
    request.target = AppActionTarget::NativeCliVersion {
        version: "0.175.0".into(),
        installation_id: Some(AppInstallationId("host1".into())),
    };
    assert!(selection(&request, Some(("host1", "0.174.0")), WindowsX64, &[]).is_ok());
    for old in [("host2", "0.174.0"), ("host1", "0.175.0"), ("host1", "0.176.0")] {
        assert!(selection(&request, Some(old), WindowsX64, &[]).is_err());
    }
}

#[test]
fn native_cli_windows_architecture_and_product_are_not_inferred_from_filename() {
    let mut bytes = [0u8; 90];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60] = 64;
    bytes[64..70].copy_from_slice(b"PE\0\0\x64\x86");
    bytes[86] = 2;
    bytes[88..].copy_from_slice(&[11, 2]);
    assert!(pe_matches(std::io::Cursor::new(bytes), WindowsX64));
    assert!(!pe_matches(std::io::Cursor::new(bytes), WindowsArm64));
    assert_eq!(executable(AppId::Cursor, WindowsArm64).as_deref(), Some("cursor-agent"));
    assert_eq!(executable(AppId::ClaudeDesktop, WindowsX64), None);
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
    use crate::local::{self, WriteEnvironment};
    use app_discovery::{native_cli::LocalReadEnvironment, windows};
    use config_runtime_paths::windows_private_dir::{PrivateTempDir, create_or_verify};

    fn fixture() -> (PrivateTempDir, LocalReadEnvironment, WriteEnvironment) {
        let root = PrivateTempDir::new_in(&std::env::temp_dir(), "native-cli-").unwrap();
        let prefix = root.path().join("private");
        create_or_verify(&prefix).unwrap();
        let tools = windows::host_directories();
        let npm = windows::find_executable("npm", &tools, Some(".CMD"));
        let env = LocalReadEnvironment {
            host_id: "windows".into(),
            home: root.path().into(),
            search_paths: vec![prefix.join("bin")],
            applications: root.path().into(),
        };
        (root, env, WriteEnvironment { prefix, npm, tools })
    }
    fn install(app_id: AppId, version: &str) -> AppActionPreviewRequest {
        AppActionPreviewRequest {
            app_id,
            action: AppLifecycleAction::Install,
            target: AppActionTarget::NativeCliVersion {
                version: version.into(),
                installation_id: None,
            },
        }
    }

    #[test]
    fn native_cli_windows_prefix_identity_and_stale_preview() {
        let (_root, env, write) = fixture();
        let request = install(AppId::Omp, "19.4.10");
        let plan = local::preview(request.clone(), &env, &write).unwrap();
        std::fs::rename(&write.prefix, env.home.join("original")).unwrap();
        create_or_verify(&write.prefix).unwrap();
        assert_eq!(local::run(plan, env, write).unwrap_err(), "installation changed since preview");
        let (_root, env, write) = fixture();
        std::fs::create_dir(write.prefix.join(".previous-omp")).unwrap();
        assert!(local::preview(request.clone(), &env, &write).is_err());
        let (_root, env, write) = fixture();
        std::fs::create_dir(write.prefix.join("omp")).unwrap();
        assert!(local::preview(request, &env, &write).is_err());
    }

    #[test]
    fn native_cli_windows_does_not_import_unknown_or_unix_releases() {
        let (_root, env, write) = fixture();
        for app in [AppId::ShiJu, AppId::Poolside, AppId::ClaudeDesktop, AppId::Aionrs] {
            assert!(local::preview(install(app, "0.2.11"), &env, &write).is_err());
        }
    }

    #[tokio::test]
    async fn native_cli_windows_process_cancel_waits_for_job_shutdown() {
        use app_lifecycle::operations::{Operation, Phase};
        let (_root, env, _write) = fixture();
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
