#[test]
fn acp_skill_mount_qwen_respects_platform_review() {
    assert_eq!(super::super::validate("qwen", true).is_ok(), !cfg!(any(target_os = "linux", windows)));
    assert!(super::super::validate("qwen", false).is_ok());
}

#[test]
fn acp_skill_coexistence_qwen_empty_selection_and_conflicting_override() {
    let mut config = agent_config::schema::AcpAgentConfig::default();
    super::configure(&mut config, None).unwrap();
    assert!(!config.env.contains_key(super::ROOT_ENV));
    config.env.insert(super::ROOT_ENV.into(), "/untrusted".into());
    assert!(super::configure(&mut config, None).is_err());
}

#[test]
fn acp_skill_coexistence_qwen_unreviewed_executable_is_rejected_before_environment_changes() {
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
        "qwen-negative",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let mut config = agent_config::schema::AcpAgentConfig {
        command: root.path().join("missing-qwen").to_string_lossy().into(),
        ..Default::default()
    };
    assert!(super::configure(&mut config, Some(&view)).is_err());
    assert!(!config.env.contains_key(super::ROOT_ENV));
}
