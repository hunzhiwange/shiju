use super::*;
use app_discovery::registry::NativeCliRegistry;
use app_versions::latest::UnknownReason;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};
use vw_api_app_operations::{NativeCliStatus, NativeCliVersionMode};

#[path = "local_native_cli_tests/employee.rs"]
mod employee;

fn executable(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, contents).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

struct Fixture {
    root: tempfile::TempDir,
    env: LocalReadEnvironment,
    exec: HostExecutionEnvironment,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let home = root.path().join("home");
        let shell_bin = home.join("shell-bin");
        let extra_bin = home.join(".npm-global/bin");
        let tools_bin = root.path().join("tools");
        for dir in [&home, &shell_bin, &extra_bin, &tools_bin] {
            fs::create_dir_all(dir).unwrap();
        }
        let registry_path = root.path().join("config/native-cli-registry.json");
        let env = LocalReadEnvironment {
            host_id: "native-cli-fixture".into(),
            home: home.clone(),
            search_paths: vec![shell_bin.clone(), extra_bin, tools_bin],
            applications: root.path().join("Applications"),
        };
        let exec = HostExecutionEnvironment::new(vec![shell_bin], registry_path);
        Self { root, env, exec }
    }

    fn shell_bin(&self) -> PathBuf {
        self.exec.shell_paths[0].clone()
    }

    fn extra_bin(&self) -> PathBuf {
        self.env.search_paths[1].clone()
    }

    fn tools_bin(&self) -> PathBuf {
        self.env.search_paths[2].clone()
    }

    fn registry(&self) -> NativeCliRegistry {
        NativeCliRegistry::new(&self.exec.registry_path)
    }

    fn status(&self, app: AppId) -> NativeCliStatus {
        native_cli_status(app, &self.env, &self.exec).unwrap()
    }
}

#[test]
fn native_cli_auto_registers_discovered_official_binary_and_respects_manual_override() {
    let fixture = Fixture::new();
    let extra_claude = fixture.extra_bin().join("claude");
    executable(&extra_claude, "#!/bin/sh\nprintf 'claude 2.1.0\\n'\n");

    // 1. Auto-registers discovered Runnable installation when registry is empty.
    // Because extra_bin is NOT in shell_paths, is_path_default must be false.
    let initial = fixture.status(AppId::Claude);
    assert_eq!(initial.installations.len(), 1);
    let extra_inst = &initial.installations[0];
    assert!(!extra_inst.is_path_default);
    assert_eq!(extra_inst.version.as_deref(), Some("2.1.0"));
    assert_eq!(initial.registered_path.as_deref(), Some(extra_inst.path.as_str()));
    assert_eq!(initial.registered_installation.as_ref(), Some(&extra_inst.id));
    assert_eq!(
        fixture.registry().get(&fixture.env.host_id, AppId::Claude).unwrap(),
        Some(PathBuf::from(&extra_inst.path))
    );
    assert_eq!(initial.version_mode, NativeCliVersionMode::InPlace);

    // 2. Adding a PATH-default binary does not clobber existing valid registration,
    // while accurately reporting is_path_default only for shell_paths first match.
    let shell_claude = fixture.shell_bin().join("claude");
    executable(&shell_claude, "#!/bin/sh\nprintf 'claude 2.0.0\\n'\n");
    let second = fixture.status(AppId::Claude);
    assert_eq!(second.installations.len(), 2);
    assert_eq!(second.registered_path.as_deref(), Some(extra_inst.path.as_str()));
    assert_eq!(second.installations[0].id, extra_inst.id);
    assert!(!second.installations[0].is_path_default);
    assert!(second.installations[1].is_path_default);

    // 3. Manual override accepts directory or file outside search_paths, rejects invalid inputs.
    let custom_dir = fixture.root.path().join("custom-claude");
    let custom_claude = custom_dir.join("claude");
    executable(
        &custom_claude,
        "#!/bin/sh\nif [ \"$1\" = \"update\" ]; then exit 0; fi\nprintf 'claude 2.2.0\\n'\n",
    );

    let overridden = register_native_cli(
        AppId::Claude,
        &fixture.env,
        &fixture.exec,
        Some(custom_dir.to_str().unwrap()),
    )
    .unwrap();
    let expected_custom = custom_claude.to_string_lossy().into_owned();
    assert_eq!(overridden.registered_path.as_deref(), Some(expected_custom.as_str()));
    assert_eq!(overridden.installations[0].path, expected_custom);
    assert_eq!(overridden.installations[0].version.as_deref(), Some("2.2.0"));
    assert!(!overridden.installations[0].is_path_default);
    assert_eq!(overridden.registered_installation.as_ref(), Some(&overridden.installations[0].id));

    // Reject command mismatch, managed acp-runtime path, and failing probe without altering registry.
    let wrong_name = custom_dir.join("codex");
    executable(&wrong_name, "#!/bin/sh\nprintf 'codex 1.0.0\\n'\n");
    assert!(
        register_native_cli(
            AppId::Claude,
            &fixture.env,
            &fixture.exec,
            Some(wrong_name.to_str().unwrap()),
        )
        .is_err()
    );

    let acp_runtime_bin = fixture.root.path().join("acp-runtime/claude");
    executable(&acp_runtime_bin, "#!/bin/sh\nprintf 'claude 9.9.9\\n'\n");
    assert!(
        register_native_cli(
            AppId::Claude,
            &fixture.env,
            &fixture.exec,
            Some(acp_runtime_bin.to_str().unwrap()),
        )
        .is_err()
    );

    let broken_dir = fixture.root.path().join("broken");
    let broken_claude = broken_dir.join("claude");
    executable(&broken_claude, "#!/bin/sh\nexit 1\n");
    assert!(
        register_native_cli(
            AppId::Claude,
            &fixture.env,
            &fixture.exec,
            Some(broken_claude.to_str().unwrap()),
        )
        .is_err()
    );
    assert_eq!(
        fixture.registry().get(&fixture.env.host_id, AppId::Claude).unwrap(),
        Some(custom_claude)
    );

    // 4. Passing None or whitespace clears manual override and re-auto-locates PATH default.
    let reset =
        register_native_cli(AppId::Claude, &fixture.env, &fixture.exec, Some("   ")).unwrap();
    let expected_shell = shell_claude.to_string_lossy().into_owned();
    assert_eq!(reset.registered_path.as_deref(), Some(expected_shell.as_str()));
    assert!(reset.installations[0].is_path_default);

    // 5. If registered binary disappears on disk, status clears stale entry and auto-registers fallback.
    fs::remove_file(&shell_claude).unwrap();
    let recovered = fixture.status(AppId::Claude);
    assert_eq!(recovered.registered_path.as_deref(), Some(extra_inst.path.as_str()));
}

#[test]
fn native_cli_registers_acp_initialize_adapters_glm_and_corust() {
    let fixture = Fixture::new();
    let custom = fixture.root.path().join("adapters");
    let glm = custom.join("glm-acp-agent");
    executable(
        &glm,
        r#"#!/bin/sh
read -r line
case "$line" in
    *'"method":"initialize"'*)
        printf '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentInfo":{"name":"glm-acp-agent","version":"0.4.2"}}}\n'
        ;;
    *) exit 1 ;;
esac
"#,
    );
    let corust = custom.join("corust-agent-acp");
    executable(
        &corust,
        r#"#!/bin/sh
read -r line
case "$line" in
    *'"method":"initialize"'*)
        printf '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentInfo":{"name":"corust-acp","version":"0.1.0"}}}\n'
        ;;
    *) exit 1 ;;
esac
"#,
    );

    let glm_status = register_native_cli(
        AppId::GlmAgent,
        &fixture.env,
        &fixture.exec,
        Some(glm.to_str().unwrap()),
    )
    .unwrap();
    assert_eq!(glm_status.installations[0].version.as_deref(), Some("0.4.2"));
    assert_eq!(glm_status.installations[0].runtime_status, AppInstallationRuntimeStatus::Runnable);
    assert_eq!(glm_status.registered_installation.as_ref(), Some(&glm_status.installations[0].id));

    let corust_status = register_native_cli(
        AppId::CorustAgent,
        &fixture.env,
        &fixture.exec,
        Some(custom.to_str().unwrap()),
    )
    .unwrap();
    assert_eq!(corust_status.installations[0].version.as_deref(), Some("0.1.0"));
    assert_eq!(
        corust_status.registered_installation.as_ref(),
        Some(&corust_status.installations[0].id)
    );
    assert_eq!(corust_status.version_mode, NativeCliVersionMode::Unavailable);
}

#[tokio::test]
async fn native_cli_install_and_update_run_in_real_home_and_update_registry() {
    let fixture = Fixture::new();

    // Without npm/uv in search_paths, npm/uv recipes report can_install == false,
    // while bash+curl official script recipes (e.g., Agy) do not require node/npm!
    let without_npm = fixture.status(AppId::Codex);
    assert!(!without_npm.can_install);
    assert_eq!(without_npm.version_mode, NativeCliVersionMode::InPlace);
    assert!(!without_npm.manual_guidance.is_empty());

    let agy_without_npm = fixture.status(AppId::Agy);
    assert!(agy_without_npm.can_install);
    assert_eq!(agy_without_npm.version_mode, NativeCliVersionMode::InPlace);

    // Provide mock npm in tools_bin that verifies execution in real HOME with no isolated npm_config_prefix.
    let npm_prefix = fixture.env.home.join(".npm-global");
    let npm_bin = npm_prefix.join("bin");
    let npm_script = npm_bin.join("npm");
    let state_file = fixture.root.path().join("codex-next-version");
    fs::write(&state_file, "1.0.0").unwrap();
    let env_record = fixture.root.path().join("npm-env-record");
    executable(&npm_bin.join("node"), "#!/bin/sh\nprintf 'v24.0.0\\n'\n");
    executable(
        &npm_script,
        &format!(
            r#"#!/bin/sh
set -eu
printf 'HOME=%s\nPWD=%s\nPREFIX=%s\nARGS=%s\n' "$HOME" "$PWD" "${{npm_config_prefix:-UNSET}}" "$*" >> '{record}'
if [ "$1" = "i" ] && [ "$2" = "-g" ] && [ "$3" = "@openai/codex@latest" ]; then
    ver=$(cat '{state}')
    pkg="$HOME/.npm-global/lib/node_modules/@openai/codex"
    mkdir -p "$pkg" "$HOME/.npm-global/bin"
    printf '{{"name":"@openai/codex","version":"%s","bin":{{"codex":"cli.js"}}}}\n' "$ver" > "$pkg/package.json"
    printf '#!/bin/sh\nprintf "codex %s\\n"\n' "$ver" > "$pkg/cli.js"
    chmod 700 "$pkg/cli.js"
    ln -sf "../lib/node_modules/@openai/codex/cli.js" "$HOME/.npm-global/bin/codex"
    exit 0
fi
if [ "$1" = "uninstall" ] && [ "$2" = "-g" ]; then
    rm -f "$HOME/.npm-global/bin/codex"
    rm -rf "$HOME/.npm-global/lib/node_modules/@openai/codex"
    exit 0
fi
exit 2
"#,
            record = env_record.display(),
            state = state_file.display(),
        ),
    );

    let before_install = fixture.status(AppId::Codex);
    assert!(before_install.can_install);
    assert_eq!(before_install.version_mode, NativeCliVersionMode::InPlace);

    // 1. Install in real HOME and verify auto-registration.
    let install_req = AppActionPreviewRequest {
        app_id: AppId::Codex,
        action: AppLifecycleAction::Install,
        target: AppActionTarget::Environment { environment: before_install.environment.clone() },
    };
    let install_plan = preview(install_req, &fixture.env, &fixture.exec).unwrap();
    run(
        install_plan,
        LocalReadEnvironment {
            host_id: fixture.env.host_id.clone(),
            home: fixture.env.home.clone(),
            search_paths: fixture.env.search_paths.clone(),
            applications: fixture.env.applications.clone(),
        },
        fixture.exec.clone(),
    )
    .unwrap();

    let expected_codex = npm_bin.join("codex");
    assert_eq!(
        fixture.registry().get(&fixture.env.host_id, AppId::Codex).unwrap(),
        Some(expected_codex.clone())
    );
    let installed = fixture.status(AppId::Codex);
    assert!(!installed.can_install);
    assert!(installed.can_update);
    let inst_id = installed.managed_installation.clone().expect("managed installation id");
    assert_eq!(installed.registered_installation.as_ref(), Some(&inst_id));
    assert_eq!(installed.installations[0].version.as_deref(), Some("1.0.0"));

    // 2. Update in place in real HOME and verify version & registry stay consistent.
    fs::write(&state_file, "1.1.0").unwrap();
    let update_req = AppActionPreviewRequest {
        app_id: AppId::Codex,
        action: AppLifecycleAction::Update,
        target: AppActionTarget::Installation { installation_id: inst_id.clone() },
    };
    let update_plan = preview(update_req, &fixture.env, &fixture.exec).unwrap();
    run(
        update_plan,
        LocalReadEnvironment {
            host_id: fixture.env.host_id.clone(),
            home: fixture.env.home.clone(),
            search_paths: fixture.env.search_paths.clone(),
            applications: fixture.env.applications.clone(),
        },
        fixture.exec.clone(),
    )
    .unwrap();

    let updated = fixture.status(AppId::Codex);
    assert_eq!(updated.installations[0].version.as_deref(), Some("1.1.0"));
    assert_eq!(
        fixture.registry().get(&fixture.env.host_id, AppId::Codex).unwrap(),
        Some(expected_codex)
    );

    let recorded = fs::read_to_string(&env_record).unwrap();
    let real_home = format!("HOME={}", fixture.env.home.display());
    assert!(recorded.contains(&real_home), "{recorded}");
    assert!(recorded.contains("PREFIX=UNSET"), "{recorded}");

    // 3. Uninstall removes binary and clears matching registered entry from NativeCliRegistry.
    let uninstall_req = AppActionPreviewRequest {
        app_id: AppId::Codex,
        action: AppLifecycleAction::Uninstall,
        target: AppActionTarget::Installation { installation_id: inst_id },
    };
    let uninstall_plan = preview(uninstall_req, &fixture.env, &fixture.exec).unwrap();
    uninstall(
        uninstall_plan,
        LocalReadEnvironment {
            host_id: fixture.env.host_id.clone(),
            home: fixture.env.home.clone(),
            search_paths: fixture.env.search_paths.clone(),
            applications: fixture.env.applications.clone(),
        },
        fixture.exec.clone(),
        || Ok(()),
    )
    .await
    .unwrap();
    assert_eq!(fixture.registry().get(&fixture.env.host_id, AppId::Codex).unwrap(), None);
    assert!(fixture.status(AppId::Codex).installations.is_empty());
}

#[tokio::test]
async fn native_cli_uv_companion_and_permissions_and_unsupported_releases() {
    let fixture = Fixture::new();

    // Vibe requires uv for install and update.
    assert!(!fixture.status(AppId::Vibe).can_install);
    let uv = fixture.tools_bin().join("uv");
    let vibe_bin = fixture.env.home.join(".local/bin/vibe");
    let vibe_real = fixture.env.home.join(".local/share/uv/tools/mistral-vibe/bin/vibe");
    executable(
        &uv,
        &format!(
            r#"#!/bin/sh
set -eu
if [ "$1 $2 $3" = "tool install mistral-vibe" ]; then
    mkdir -p '{real_dir}' '{bin_dir}'
    printf '#!/bin/sh\nprintf "vibe 0.5.0\\n"\n' > '{real}'
    chmod 700 '{real}'
    ln -sf '{real}' '{bin}'
    exit 0
fi
if [ "$1 $2 $3" = "tool upgrade mistral-vibe" ]; then
    printf '#!/bin/sh\nprintf "vibe 0.6.0\\n"\n' > '{real}'
    chmod 700 '{real}'
    exit 0
fi
exit 1
"#,
            real_dir = vibe_real.parent().unwrap().display(),
            bin_dir = vibe_bin.parent().unwrap().display(),
            real = vibe_real.display(),
            bin = vibe_bin.display(),
        ),
    );
    assert!(fixture.status(AppId::Vibe).can_install);

    let read_only = fixture.exec.clone().with_permissions(false, false);
    let denied_status = native_cli_status(AppId::Vibe, &fixture.env, &read_only).unwrap();
    assert!(!denied_status.can_install);
    assert!(
        preview(
            AppActionPreviewRequest {
                app_id: AppId::Vibe,
                action: AppLifecycleAction::Install,
                target: AppActionTarget::Environment {
                    environment: denied_status.environment.clone()
                },
            },
            &fixture.env,
            &read_only,
        )
        .is_err()
    );

    let install_plan = preview(
        AppActionPreviewRequest {
            app_id: AppId::Vibe,
            action: AppLifecycleAction::Install,
            target: AppActionTarget::Environment { environment: denied_status.environment },
        },
        &fixture.env,
        &fixture.exec,
    )
    .unwrap();
    run(
        install_plan,
        LocalReadEnvironment {
            host_id: fixture.env.host_id.clone(),
            home: fixture.env.home.clone(),
            search_paths: fixture.env.search_paths.clone(),
            applications: fixture.env.applications.clone(),
        },
        fixture.exec.clone(),
    )
    .unwrap();

    let installed = fixture.status(AppId::Vibe);
    assert!(installed.can_update);
    assert_eq!(
        fixture.registry().get(&fixture.env.host_id, AppId::Vibe).unwrap(),
        Some(vibe_bin.clone())
    );
    let read_only_installed = native_cli_status(AppId::Vibe, &fixture.env, &read_only).unwrap();
    assert!(!read_only_installed.can_update);
    assert!(read_only_installed.managed_installation.is_none());

    let update_plan = preview(
        AppActionPreviewRequest {
            app_id: AppId::Vibe,
            action: AppLifecycleAction::Update,
            target: AppActionTarget::Installation {
                installation_id: installed.managed_installation.unwrap(),
            },
        },
        &fixture.env,
        &fixture.exec,
    )
    .unwrap();
    run(
        update_plan,
        LocalReadEnvironment {
            host_id: fixture.env.host_id.clone(),
            home: fixture.env.home.clone(),
            search_paths: fixture.env.search_paths.clone(),
            applications: fixture.env.applications.clone(),
        },
        fixture.exec.clone(),
    )
    .unwrap();
    assert_eq!(fixture.status(AppId::Vibe).installations[0].version.as_deref(), Some("0.6.0"));

    // Fixed release list is unsupported for third-party CLIs.
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for app in [AppId::Codex, AppId::OpenCode, AppId::Agy, AppId::Vibe] {
        assert_eq!(
            native_cli_releases(&client, app).await.unwrap_err(),
            UnknownReason::Unsupported
        );
    }
}

#[test]
fn native_cli_harn_and_nova_reject_internal_acp_runtime_markers() {
    let fixture = Fixture::new();
    let harn_dir = fixture.root.path().join("patched-harn");
    executable(&harn_dir.join("harn"), "#!/bin/sh\nprintf 'harn 1.0.0\\n'\n");
    fs::write(harn_dir.join("shiju_stdio.py"), "").unwrap();
    assert!(
        register_native_cli(
            AppId::Harn,
            &fixture.env,
            &fixture.exec,
            Some(harn_dir.to_str().unwrap()),
        )
        .is_err()
    );

    let nova_pkg = fixture.root.path().join("node_modules/@compass-ai/nova");
    executable(&nova_pkg.join("scripts/bin-wrapper.mjs"), "#!/bin/sh\nprintf 'nova 1.0.0\\n'\n");
    fs::create_dir_all(nova_pkg.join("dist")).unwrap();
    fs::write(nova_pkg.join("dist/shiju-session-model.mjs"), "").unwrap();
    let nova_bin = fixture.root.path().join("nova-bin/nova");
    fs::create_dir_all(nova_bin.parent().unwrap()).unwrap();
    symlink(nova_pkg.join("scripts/bin-wrapper.mjs"), &nova_bin).unwrap();
    assert!(
        register_native_cli(
            AppId::Nova,
            &fixture.env,
            &fixture.exec,
            Some(nova_bin.to_str().unwrap()),
        )
        .is_err()
    );
}
