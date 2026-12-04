use super::super::MountedSkills;

#[test]
fn acp_skill_coexistence_sigit_empty_selection_registers_no_sources() {
    assert_eq!(super::selection(None::<&MountedSkills>).unwrap(), "[]");
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_sigit_empty_selection_keeps_readonly_launch_environment() {
    use crate::acp::model_source::profile::AcpLaunchProfile;
    use model_transport::RelayIdentity;

    let mut profile = AcpLaunchProfile::new(
        &Default::default(),
        RelayIdentity {
            tenant: Default::default(),
            project: "test".into(),
            session: "test".into(),
            provider: "test".into(),
            model: "test".into(),
            generation: 0,
        },
    )
    .unwrap();
    super::configure(&mut profile, None::<&MountedSkills>).unwrap();
    assert!(!profile.config().env.contains_key("SIGIT_MANAGED_SKILL_DIRS"));
}

#[cfg(target_os = "linux")]
#[test]
fn sigit_linux_mcp_remains_closed_without_production_approvals() {
    use crate::acp::request::validate_linux_session_mcp;
    use vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel;

    assert!(!super::super::sigit_linux_gateway_mcp());
    assert!(validate_linux_session_mcp("sigit", SessionModel, false).is_ok());
    assert!(validate_linux_session_mcp("sigit", SessionModel, true).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn sigit_linux_skill_mount_requires_separate_review() {
    assert!(super::super::validate("sigit", false).is_ok());
    assert!(super::super::validate("sigit", true).is_err());
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn acp_skill_coexistence_sigit_registers_only_the_validated_view() {
    use std::fs;

    let workspace = tempfile::tempdir().unwrap();
    let selected = workspace.path().join("selected");
    fs::create_dir(&selected).unwrap();
    fs::create_dir(workspace.path().join("unselected")).unwrap();
    let body = selected.join("SKILL.md");
    fs::write(&body, "---\nname: selected\ndescription: fixture\n---\nSelected.").unwrap();
    let view = MountedSkills::prepare(
        &[acp_types::SessionSkillMount {
            name: "selected".into(),
            path: selected.to_str().unwrap().into(),
        }],
        workspace.path(),
        "sigit-coexistence",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();

    assert!(super::super::validate("sigit", true).is_ok());
    let config: serde_json::Value =
        serde_json::from_str(&super::selection(Some(&view)).unwrap()).unwrap();
    assert_eq!(
        config,
        serde_json::json!([[
            view.0.root().canonicalize().unwrap().join("selected"),
            selected.canonicalize().unwrap(),
        ]])
    );

    fs::write(body, "changed after selection").unwrap();
    assert!(super::selection(Some(&view)).is_err());
}
