#[test]
fn acp_skill_mount_kiro_selected_mounts_use_reviewed_native_contract() {
    assert_eq!(super::super::validate("kiro", true).is_ok(), !cfg!(target_os = "linux"));
}

#[test]
fn acp_skill_mount_kiro_empty_selection_preserves_existing_cli_use() {
    assert!(super::super::validate("kiro", false).is_ok());
}

#[test]
fn acp_skill_mount_kiro_empty_selection_and_conflicting_override_fail_closed() {
    let mut config = agent_config::schema::AcpAgentConfig::default();
    super::configure(&mut config, None).unwrap();
    assert_eq!(config.env[super::ROOT_ENV], "");
    assert!(super::configure(&mut config, None).is_err());
}

#[test]
fn windows_kiro_skill_runtime_overrides_reject_case_variants_before_mutation() {
    for key in [
        super::ROOT_ENV,
        "KIRO_KAS_SERVER_PATH",
        "KIRO_KAS_NODE_PATH",
        "KAS_BUNDLE_PATH",
        "KIRO_AGENT_CONFIG_DIR",
        "ASBX_KIRO_MANDATORY_MCPS",
    ] {
        let variants = [
            key.to_owned(),
            key.to_ascii_lowercase(),
            format!("{}{}", &key[..1], key[1..].to_ascii_lowercase()),
        ];
        for spelling in variants {
            // An empty value is still an override in a Windows environment.
            for value in ["", "unreviewed-fixture"] {
                let mut config = agent_config::schema::AcpAgentConfig::default();
                config.env.insert(spelling.clone(), value.into());
                let original = config.env.clone();
                assert!(super::configure(&mut config, None).is_err(), "{spelling}");
                assert_eq!(config.env, original);
            }
        }
    }
}

#[test]
fn windows_kiro_skill_view_preserves_owned_model_environment() {
    let mut config = agent_config::schema::AcpAgentConfig::default();
    config.env.insert("KIRO_HOME".into(), "private-fixture".into());
    config.env.insert("KIRO_RUNTIME_DIR".into(), "runtime-fixture".into());
    config.env.insert("KIRO_NO_AUTO_UPDATE".into(), "1".into());
    let original = config.env.clone();
    super::configure(&mut config, None).unwrap();
    assert_eq!(config.env.remove(super::ROOT_ENV).as_deref(), Some(""));
    assert_eq!(config.env, original);
}

#[test]
fn acp_skill_mount_kiro_unreviewed_executable_is_rejected_before_environment_changes() {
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
        "kiro-negative",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let mut config = agent_config::schema::AcpAgentConfig {
        command: root.path().join("missing-kiro").to_string_lossy().into(),
        ..Default::default()
    };
    assert!(super::configure(&mut config, Some(&view)).is_err());
    assert!(!config.env.contains_key(super::ROOT_ENV));
}
