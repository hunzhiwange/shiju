use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

fn executable(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"fixture").unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn bundled_codex_is_discoverable_without_a_gateway_path_entry() {
    let root = tempfile::tempdir().unwrap();
    let mut env = LocalReadEnvironment {
        host_id: "fixture-host".into(),
        home: root.path().to_owned(),
        search_paths: vec![root.path().join("bin")],
        applications: root.path().join("Applications"),
    };
    let bundled = env
        .applications
        .join("ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex");
    executable(&bundled);

    assert_eq!(locate_cli(AppId::Codex, &env).unwrap(), bundled.canonicalize().unwrap());
    let id = installation_id(&env.host_id, AppId::Codex, bundled.to_str().unwrap());
    assert!(resolve_cli_installation(AppId::Codex, &env, &id).unwrap());

    let path_install = env.search_paths[0].join("codex");
    executable(&path_install);
    env.search_paths.push(bundled.parent().unwrap().to_owned());
    let candidates =
        cli_entries(AppId::Codex, "codex", &env, true).collect::<io::Result<Vec<_>>>().unwrap();
    assert_eq!(candidates, [path_install, bundled]);
}

#[test]
fn discovery_installation_id_binds_product_and_preserves_existing_grok_id() {
    let path = "/bin/shared";
    let grok = installation_id("host", AppId::GrokBuild, path);
    assert_eq!(grok.0, URL_SAFE_NO_PAD.encode("4:host:4:grok:11:/bin/shared"));
    assert_ne!(grok, installation_id("host", AppId::Codex, path));
    assert_ne!(grok, installation_id("other", AppId::GrokBuild, path));
}

fn version_script(path: &Path, version: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, format!("#!/bin/sh\nprintf 'hermes {version}\\n'\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn read_native_cli_marks_path_default_only_for_real_shell_path_and_includes_registered_path() {
    let root = tempfile::tempdir().unwrap();
    let hermes_default_dir = root.path().join(".hermes/bin");
    let shell_empty_dir = root.path().join("shell-empty");
    let shell_second_dir = root.path().join("shell-second");
    let manual_reg_dir = root.path().join("manual-registered");
    for dir in [&hermes_default_dir, &shell_empty_dir, &shell_second_dir, &manual_reg_dir] {
        fs::create_dir_all(dir).unwrap();
    }

    let hermes_official = hermes_default_dir.join("hermes");
    version_script(&hermes_official, "1.2.0");

    let entry = vw_api_app_identity::AppCatalogEntry {
        id: AppId::Hermes,
        name: "Hermes".into(),
        cli_command: Some("hermes".into()),
        runtime_kinds: vec![vw_api_app_identity::AppRuntimeKind::NativeCli],
    };
    let mut env = LocalReadEnvironment {
        host_id: "fixture-host".into(),
        home: root.path().to_owned(),
        search_paths: vec![hermes_default_dir.clone()],
        applications: root.path().join("Applications"),
    };
    let probe_paths = vec![PathBuf::from("/usr/bin"), PathBuf::from("/bin")];

    let report_not_in_path = read_native_cli_registered(
        &entry,
        &env,
        std::slice::from_ref(&shell_empty_dir),
        None,
        &probe_paths,
        false,
    )
    .unwrap();
    assert_eq!(report_not_in_path.installations.len(), 1);
    assert_eq!(report_not_in_path.installations[0].path, hermes_official.to_string_lossy());
    assert!(!report_not_in_path.installations[0].is_path_default);
    assert_eq!(report_not_in_path.installations[0].source, AppInstallationSource::Native);
    assert_eq!(report_not_in_path.installations[0].version.as_deref(), Some("1.2.0"));

    let shell_hit = shell_second_dir.join("hermes");
    version_script(&shell_hit, "1.1.0");
    let manual_registered = manual_reg_dir.join("hermes");
    version_script(&manual_registered, "2.0.0");
    env.search_paths = vec![hermes_default_dir.clone(), shell_second_dir.clone()];
    let shell_paths = vec![shell_empty_dir, shell_second_dir.clone()];

    let report_with_registered = read_native_cli_registered(
        &entry,
        &env,
        &shell_paths,
        Some(&manual_registered),
        &probe_paths,
        false,
    )
    .unwrap();
    assert_eq!(report_with_registered.installations.len(), 3);
    assert_eq!(report_with_registered.installations[0].path, manual_registered.to_string_lossy());
    assert!(!report_with_registered.installations[0].is_path_default);
    assert_eq!(report_with_registered.installations[1].path, shell_hit.to_string_lossy());
    assert!(report_with_registered.installations[1].is_path_default);
    assert_eq!(report_with_registered.installations[2].path, hermes_official.to_string_lossy());
    assert!(!report_with_registered.installations[2].is_path_default);

    let symlink_registered = root.path().join("links/hermes");
    fs::create_dir_all(symlink_registered.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&shell_hit, &symlink_registered).unwrap();
    let report_aliased = read_native_cli_registered(
        &entry,
        &env,
        &shell_paths,
        Some(&symlink_registered),
        &probe_paths,
        false,
    )
    .unwrap();
    assert_eq!(report_aliased.installations.len(), 2);
    assert_eq!(report_aliased.installations[0].path, symlink_registered.to_string_lossy());
    assert!(report_aliased.installations[0].is_path_default);
}

#[test]
fn read_native_cli_registered_with_probe_supports_custom_probe_and_skips_stale_registration() {
    let root = tempfile::tempdir().unwrap();
    let bin_dir = root.path().join(".local/bin");
    let adapter = bin_dir.join("glm-acp-agent");
    executable(&adapter);
    let stale_registered = root.path().join("deleted/glm-acp-agent");

    let entry = vw_api_app_identity::AppCatalogEntry {
        id: AppId::GlmAgent,
        name: "GLM ACP".into(),
        cli_command: Some("glm-acp-agent".into()),
        runtime_kinds: vec![vw_api_app_identity::AppRuntimeKind::AcpAdapter],
    };
    let env = LocalReadEnvironment {
        host_id: "fixture-host".into(),
        home: root.path().to_owned(),
        search_paths: vec![bin_dir],
        applications: root.path().join("Applications"),
    };
    let report = read_native_cli_registered_with_probe(
        &entry,
        &env,
        &[],
        Some(&stale_registered),
        false,
        |_| true,
        |_| {
            Ok(version::VersionProbe {
                installed: true,
                version: Some("1.17.1".into()),
                runtime_status: vw_api_app_identity::AppInstallationRuntimeStatus::Runnable,
            })
        },
    )
    .unwrap();
    assert_eq!(report.installations.len(), 1);
    assert_eq!(report.installations[0].path, adapter.to_string_lossy());
    assert!(!report.installations[0].is_path_default);
    assert_eq!(report.installations[0].source, AppInstallationSource::Native);
}
