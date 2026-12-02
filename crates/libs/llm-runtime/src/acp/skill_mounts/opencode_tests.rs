#[test]
fn acp_skill_mount_opencode_selected_mounts_use_reviewed_native_contract() {
    let result = super::super::validate("opencode", true);
    assert_eq!(result.is_ok(), !cfg!(any(target_os = "linux", windows)));
}

#[test]
fn acp_skill_mount_opencode_empty_selection_preserves_existing_cli_use() {
    assert!(super::super::validate("opencode", false).is_ok());
}

#[test]
#[cfg(not(windows))]
fn acp_skill_mount_opencode_empty_selection_and_conflicting_override_fail_closed() {
    let mut config = agent_config::schema::AcpAgentConfig::default();
    super::configure(&mut config, None).unwrap();
    assert_eq!(config.env[super::ROOT_ENV], "");
    assert!(super::configure(&mut config, None).is_err());
}

#[test]
#[cfg(windows)]
fn windows_opencode_empty_selection_keeps_stock_scanner_settings() {
    let mut config = agent_config::schema::AcpAgentConfig::default();
    config.env.insert("OPENCODE_CONFIG_DIR".into(), "private-config".into());
    super::configure(&mut config, None).unwrap();
    assert_eq!(config.env.len(), 1);
    assert_eq!(config.env["OPENCODE_CONFIG_DIR"], "private-config");
}

#[test]
#[cfg(not(windows))]
fn acp_skill_mount_opencode_unreviewed_executable_is_rejected_before_environment_changes() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("example");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("SKILL.md"), "---\nname: example\ndescription: fixture\n---\nBODY")
        .unwrap();
    let view = super::super::MountedSkills::prepare(
        &[acp_types::SessionSkillMount {
            name: "example".into(),
            path: source.to_string_lossy().into(),
        }],
        root.path(),
        "opencode-negative",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let mut config = agent_config::schema::AcpAgentConfig {
        command: root.path().join("missing-opencode").to_string_lossy().into(),
        ..Default::default()
    };
    let error =
        super::super::configure_native_scanner("opencode", &mut config, Some(&view)).unwrap_err();
    if cfg!(target_os = "linux") {
        assert!(
            error.to_string().contains("OpenCode skill mounts require a verified Linux sandbox")
        );
    }
    assert!(!config.env.contains_key(super::ROOT_ENV));
    assert!(!config.env.contains_key("OPENCODE_PURE"));
}

#[cfg(unix)]
#[test]
fn acp_skill_coexistence_opencode_scopes_selected_link_targets() {
    let temp = tempfile::tempdir().unwrap();
    let view = temp.path().join("view");
    let selected = temp.path().join("selected");
    let unselected = temp.path().join("unselected");
    for directory in [&view, &selected, &unselected] {
        std::fs::create_dir(directory).unwrap();
    }
    assert!(super::selection(&view).unwrap().1.is_empty());
    std::os::unix::fs::symlink(&selected, view.join("mounted")).unwrap();
    assert_eq!(super::selection(&view).unwrap().1, [selected.canonicalize().unwrap()]);
    std::fs::create_dir(view.join("untrusted")).unwrap();
    assert!(super::selection(&view).is_err());
}
