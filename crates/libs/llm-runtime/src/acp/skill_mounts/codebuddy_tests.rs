#[test]
fn acp_skill_mount_codebuddy_accepts_reviewed_directory_contract() {
    assert_eq!(
        super::super::validate("codebuddy", true).is_ok(),
        !cfg!(any(target_os = "linux", windows))
    );
    assert!(super::super::validate("codebuddy", false).is_ok());
}

#[cfg(windows)]
#[test]
fn windows_codebuddy_rejects_case_insensitive_skill_and_bundle_overrides() {
    for key in [
        "shiju_codebuddy_skill_root",
        "codebuddy_force_headless_bundle",
        "codebuddy_force_lite_wb_bundle",
    ] {
        let mut config = agent_config::schema::AcpAgentConfig::default();
        config.env.insert(key.into(), "fixture".into());
        let original = config.env.clone();
        assert!(super::configure(&mut config, None).is_err());
        assert_eq!(config.env, original);
    }
}

#[test]
fn acp_skill_mount_codebuddy_empty_selection_and_conflicting_override_fail_closed() {
    let mut config = agent_config::schema::AcpAgentConfig::default();
    super::configure(&mut config, None).unwrap();
    assert_eq!(config.env[super::ROOT_ENV], "");
    assert!(super::configure(&mut config, None).is_err());
}

#[test]
fn acp_skill_mount_codebuddy_unreviewed_executable_is_rejected_before_environment_changes() {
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
        "codebuddy-negative",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let mut config = agent_config::schema::AcpAgentConfig {
        command: root.path().join("missing-codebuddy").to_string_lossy().into(),
        ..Default::default()
    };
    assert!(super::configure(&mut config, Some(&view)).is_err());
    assert!(!config.env.contains_key(super::ROOT_ENV));
}
