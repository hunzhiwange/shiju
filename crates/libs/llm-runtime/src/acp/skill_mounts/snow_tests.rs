#[test]
fn acp_skill_mount_snow_accepts_reviewed_directory_contract() {
    #[cfg(not(windows))]
    assert!(super::super::validate("snow", true).is_ok());
    assert!(super::super::validate("snow", false).is_ok());
}

#[cfg(windows)]
#[test]
fn windows_snow_skill_selection_requires_reviewed_platform_gate() {
    assert!(super::super::validate("snow", true).is_err());
    assert!(super::super::validate("snow", false).is_ok());
}

#[cfg(windows)]
#[test]
fn windows_snow_rejects_case_insensitive_skill_root_override() {
    let alias = super::ROOT_ENV.to_ascii_lowercase();
    let mut config = agent_config::schema::AcpAgentConfig::default();
    config.env.insert(alias.clone(), "external".into());
    assert!(super::configure(&mut config, None).is_err());
    assert_eq!(config.env[&alias], "external");
    assert!(!config.env.contains_key(super::ROOT_ENV));
}

#[test]
fn acp_skill_mount_snow_empty_selection_and_conflicting_override_fail_closed() {
    let mut config = agent_config::schema::AcpAgentConfig::default();
    super::configure(&mut config, None).unwrap();
    assert_eq!(config.env[super::ROOT_ENV], "");
    assert!(super::configure(&mut config, None).is_err());
}

#[test]
fn acp_skill_mount_snow_unreviewed_executable_is_rejected_before_environment_changes() {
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
        "snow-negative",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let mut config = agent_config::schema::AcpAgentConfig {
        command: root.path().join("missing-snow").to_string_lossy().into(),
        ..Default::default()
    };
    assert!(super::configure(&mut config, Some(&view)).is_err());
    assert!(!config.env.contains_key(super::ROOT_ENV));
}
