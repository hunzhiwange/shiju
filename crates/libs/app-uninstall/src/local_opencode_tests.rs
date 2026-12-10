use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

#[test]
fn open_code_cli_discovers_external_installation_and_only_upgrades_owned_instance() {
    let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let prefix = root.path().join("apps");
    let bin = prefix.join("bin");
    let n_bin = root.path().join("n/bin");
    let package = prefix.join("lib/node_modules/@opencode/cli");
    for path in [&bin, &n_bin, &package] {
        std::fs::create_dir_all(path).unwrap();
    }
    for path in
        [n_bin.join("opencode"), package.join("opencode"), n_bin.join("node"), n_bin.join("npm")]
    {
        std::fs::write(&path, "#!/bin/sh\necho opencode v2.5.1\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    std::fs::write(
        package.join("package.json"),
        r#"{"name":"@opencode/cli","version":"2.5.1","bin":{"opencode":"opencode"}}"#,
    )
    .unwrap();
    std::fs::write(n_bin.join("npm"), "#!/bin/sh\necho 11.19.1\n").unwrap();
    let write = WriteEnvironment { prefix, npm: n_bin.join("npm") };
    let mut env = LocalReadEnvironment {
        host_id: "host".into(),
        home: root.path().into(),
        search_paths: vec![n_bin.clone(), bin.clone()],
        applications: root.path().join("Applications"),
    };
    let before = open_code_cli_status(&env, Some(&write)).unwrap();
    assert_eq!(before.installations[0].version.as_deref(), Some("2.5.1"));
    assert!(before.installations[0].is_path_default);
    assert!(before.managed_installation.is_none());

    symlink(package.join("opencode"), bin.join("opencode")).unwrap();
    let after = open_code_cli_status(&env, Some(&write)).unwrap();
    assert!(!after.can_install);
    let managed = after.managed_installation.unwrap();
    let external = &before.installations[0].id;
    assert_ne!(&managed, external);

    env.search_paths = vec![bin];
    let update = |id: &AppInstallationId, version: &str| AppActionPreviewRequest {
        app_id: AppId::OpenCode,
        action: AppLifecycleAction::Update,
        target: AppActionTarget::OpenCodeCliVersion {
            version: version.into(),
            installation_id: Some(id.clone()),
        },
    };
    assert!(preview(update(external, "2.6.0"), &env, &write).is_err());
    assert!(preview(update(&managed, "2.5.0"), &env, &write).is_err());
    assert!(preview(update(&managed, "https://example.invalid/opencode"), &env, &write).is_err());
    assert!(preview(update(&managed, "2.6.0"), &env, &write).is_ok());
}
