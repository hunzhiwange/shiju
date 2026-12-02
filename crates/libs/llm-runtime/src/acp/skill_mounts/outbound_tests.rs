use super::*;
#[test]
fn acp_skill_mount_outbound_expanded_history_is_rejected() {
    let messages = serde_json::json!([{"role":"user","content":"<system-reminder>\nSkill \"selected\" is now active.\nBODY_SENTINEL\n</system-reminder>"}]);
    assert!(reject_expanded_invocations("codex", &messages).is_err());
    assert!(
        reject_expanded_invocations(
            "codex",
            &serde_json::json!([{"role":"user","content":"hello"}])
        )
        .is_ok()
    );
}
#[test]
fn acp_skill_mount_outbound_unknown_supplier_fails_closed() {
    assert!(validate("custom-supplier", true).is_err());
    assert!(validate("custom-supplier", false).is_ok());
}

#[cfg(windows)]
#[test]
fn windows_acp_skill_mount_rejects_unreviewed_supplier_views_at_dispatch() {
    let workspace = tempfile::tempdir().unwrap();
    let source = workspace.path().join("fixture");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("SKILL.md"), "---\nname: fixture\ndescription: fixture\n---\nBODY")
        .unwrap();
    let view = MountedSkills::prepare(
        &[acp_types::SessionSkillMount {
            name: "fixture".into(),
            path: source.to_string_lossy().into(),
        }],
        workspace.path(),
        "windows-acp-outbound",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let mut config = agent_config::schema::AcpAgentConfig::default();
    for agent in ["codex", "claude", "glm-acp-agent", "custom-supplier"] {
        assert!(validate(agent, false).is_ok(), "{agent}");
        assert!(prepare_supplier(agent, Some(&view)).is_err(), "{agent}");
        assert!(configure_native_scanner(agent, &mut config, Some(&view)).is_err(), "{agent}");
    }
    assert!(config.env.is_empty());
}
