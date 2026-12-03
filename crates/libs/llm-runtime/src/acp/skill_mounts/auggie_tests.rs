use super::*;
use crate::acp::{host::SkillLease, skill_mounts::MountedSkills};

fn protocol_servers() -> Vec<agent_client_protocol::McpServer> {
    serde_json::from_value(serde_json::json!([
        {"type": "http", "name": "reviewed", "url": "http://127.0.0.1:1/shiju-vtcode-mcp/reviewed",
         "headers": [{"name": "Authorization", "value": "Bearer local-test-projection"}]},
        {"type": "stdio", "name": "project", "command": "/unreviewed/project-command", "args": [], "env": []}
    ])).unwrap()
}

#[test]
fn acp_linux_auggie_unowned_protocol_keeps_its_declarations() {
    let servers = protocol_servers();
    assert_eq!(
        serde_json::to_value(protocol_mcp_servers(None, &servers)).unwrap(),
        serde_json::to_value(&servers).unwrap()
    );
}

#[cfg(target_os = "linux")]
fn protocol_profile() -> (AcpLaunchProfile, Vec<agent_client_protocol::McpServer>) {
    use std::os::unix::fs::PermissionsExt;
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "auggie-protocol".into(),
        provider: "fixture".into(),
        model: "fixture".into(),
        generation: 0,
    };
    let mut profile = AcpLaunchProfile::new(&Default::default(), identity).unwrap();
    let servers = protocol_servers()[..1].to_vec();
    let approve: acp_client::ManagedMcpApproval = std::sync::Arc::new(|_, _, _, _| false);
    profile.managed_mcp = Some((servers.clone(), approve));
    profile.managed_mcp_current = Some(std::sync::Arc::new(|| true));
    let bytes =
        serde_json::to_vec(&serde_json::json!({"mcpServers":servers,"mcpTools":[]})).unwrap();
    profile.write_config("model.json", &bytes).unwrap();
    let config = profile.directory().join("linux/config");
    fs::create_dir_all(&config).unwrap();
    let staged = config.join("model.json");
    fs::write(&staged, bytes).unwrap();
    fs::set_permissions(staged, fs::Permissions::from_mode(0o600)).unwrap();
    (profile, servers)
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_auggie_owned_protocol_leaves_mcp_only_in_the_private_projection() {
    let (profile, servers) = protocol_profile();
    validate_protocol_owner(Some(&profile), &servers).unwrap();
    let directory = profile.retain_directory();
    let launch = profile.directory().to_owned();
    let sandbox = acp_client::AuggieSandbox {
        workspace: launch.join("workspace"),
        home: launch.join("linux/state"),
        history: launch.join("linux/state/history"),
        skill_roots: Vec::new(),
        relay_socket: launch.join("relay.sock"),
        launch: launch.clone(),
        launch_directory: std::sync::Arc::downgrade(&directory),
    };
    let original = serde_json::to_value(&servers).unwrap();
    assert!(protocol_mcp_servers(Some(&sandbox), &servers).is_empty());
    assert_eq!(serde_json::to_value(&servers).unwrap(), original);
    assert!(sandbox.launch_directory.upgrade().is_some());
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_auggie_protocol_rejects_missing_revoked_unreviewed_or_changed_owner() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    assert!(validate_protocol_owner(None, &[]).is_err());
    for failure in [
        "revoked",
        "unreviewed",
        "stale",
        "tampered",
        "symlink",
        "hardlink",
        "mode",
        "declarations",
    ] {
        let (mut profile, mut servers) = protocol_profile();
        let staged = profile.directory().join("linux/config/model.json");
        match failure {
            "revoked" => profile.binding.revoke(),
            "unreviewed" => profile.managed_mcp_current = None,
            "stale" => profile.managed_mcp_current = Some(std::sync::Arc::new(|| false)),
            "tampered" => fs::write(&staged, b"changed").unwrap(),
            "symlink" => {
                fs::remove_file(&staged).unwrap();
                symlink(profile.directory().join("model.json"), &staged).unwrap();
            }
            "hardlink" => {
                fs::remove_file(&staged).unwrap();
                fs::hard_link(profile.directory().join("model.json"), &staged).unwrap();
            }
            "mode" => fs::set_permissions(staged, fs::Permissions::from_mode(0o644)).unwrap(),
            "declarations" => servers.push(protocol_servers().pop().unwrap()),
            _ => unreachable!(),
        }
        assert!(validate_protocol_owner(Some(&profile), &servers).is_err(), "accepted {failure}");
    }
}

#[test]
fn acp_skill_coexistence_auggie_keeps_empty_selection_empty() {
    assert_eq!(selection(None::<&MountedSkills>).unwrap(), (String::new(), Vec::new()));
    assert_eq!(
        super::super::validate("auggie", true).is_ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64"))
            || (cfg!(target_os = "linux")
                && acp_agent_registry::reviewed_agent_command("auggie").unwrap().is_some())
    );
}

#[test]
fn acp_skill_coexistence_auggie_projects_only_selected_roots() {
    let workspace = tempfile::tempdir().unwrap();
    for name in ["native", "selected", "unselected"] {
        let path = workspace.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::write(
            path.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: fixture\n---\nFixture body"),
        )
        .unwrap();
    }
    let selected = workspace.path().join("selected");
    let view = MountedSkills::prepare(
        &[acp_types::SessionSkillMount {
            name: "selected".into(),
            path: selected.to_string_lossy().into_owned(),
        }],
        workspace.path(),
        "auggie-test",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let (root, paths) = selection(Some(&view)).unwrap();
    assert_eq!(PathBuf::from(root), view.root().canonicalize().unwrap());
    assert_eq!(paths, [view.root().canonicalize().unwrap(), selected.canonicalize().unwrap()]);
    assert!(workspace.path().join("native/SKILL.md").is_file());
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_auggie_empty_skill_snapshot_stays_empty_and_cannot_be_reused() {
    let stage = tempfile::tempdir().unwrap();
    assert!(prepare_linux_skills(None::<&MountedSkills>, stage.path()).unwrap().is_empty());
    assert!(fs::read_dir(stage.path().join("skills")).unwrap().next().is_none());
    assert!(prepare_linux_skills(None::<&MountedSkills>, stage.path()).is_err());
}

#[test]
fn acp_linux_auggie_restricted_mode_never_expands_a_read_grant() {
    use acp_types::PermissionMode;
    use vw_api_acp_model::acp_model_source::AcpModelSource as Source;
    for source in [Source::CliLocal, Source::SessionModel] {
        for mode in [None, Some(PermissionMode::DenyAll), Some(PermissionMode::ApproveReads)] {
            assert!(!restricted_launch(source, mode, true, false));
            assert!(!restricted_launch(source, mode, false, true));
            let expected = source == Source::SessionModel
                && mode == Some(PermissionMode::ApproveReads)
                && cfg!(any(
                    all(target_os = "macos", target_arch = "aarch64"),
                    all(
                        target_os = "linux",
                        target_env = "gnu",
                        any(target_arch = "x86_64", target_arch = "aarch64")
                    )
                ));
            assert_eq!(restricted_launch(source, mode, false, false), expected);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_auggie_skill_snapshot_materializes_only_the_current_selection() {
    let source = tempfile::tempdir().unwrap();
    for name in ["selected", "unselected"] {
        fs::create_dir(source.path().join(name)).unwrap();
        fs::write(
            source.path().join(name).join("SKILL.md"),
            format!("---\nname: {name}\ndescription: fixture\n---\nFixture body"),
        )
        .unwrap();
    }
    let selected = source.path().join("selected");
    let view = MountedSkills::prepare(
        &[acp_types::SessionSkillMount {
            name: "selected".into(),
            path: selected.to_string_lossy().into_owned(),
        }],
        source.path(),
        "auggie-linux-snapshot",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let stage = tempfile::tempdir().unwrap();
    let roots = prepare_linux_skills(Some(&view), stage.path()).unwrap();
    assert_eq!(roots, [stage.path().join("skills")]);
    assert!(roots[0].join("selected").symlink_metadata().unwrap().is_dir());
    assert_eq!(
        fs::read(roots[0].join("selected/SKILL.md")).unwrap(),
        fs::read(selected.join("SKILL.md")).unwrap()
    );
    assert!(!roots[0].join("unselected").exists());
    fs::write(selected.join("SKILL.md"), "changed after review").unwrap();
    let rejected = tempfile::tempdir().unwrap();
    assert!(prepare_linux_skills(Some(&view), rejected.path()).is_err());
    assert!(!rejected.path().join("skills").exists());
}
