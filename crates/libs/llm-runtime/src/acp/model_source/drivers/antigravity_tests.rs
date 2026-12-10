use super::*;
use std::{fs, path::Path};

const ENDPOINT: &str = "http://127.0.0.1:31415";

fn profile(root: &Path, session: &str) -> AcpLaunchProfile {
    let config = AcpAgentConfig {
        command: "fixture-agy".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let mut profile = AcpLaunchProfile::new_for_agent(
        "antigravity",
        &config,
        model_transport::RelayIdentity {
            tenant: Default::default(),
            project: "test-project".into(),
            session: session.into(),
            provider: "test-provider".into(),
            model: "test-model".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.bind_state_root("antigravity", root.to_path_buf()).unwrap();
    profile
}

#[test]
fn antigravity_profile_uses_private_resumable_settings_and_child_only_credentials() {
    let root = tempfile::tempdir().unwrap();
    let mut first = profile(root.path(), "session");
    configure(&mut first, ENDPOINT).unwrap();
    let token = first.binding.bearer_token().to_owned();
    let state = std::path::PathBuf::from(&first.config().args[2]);
    let path = state.join("antigravity-cli/settings.json");
    let bytes = fs::read(&path).unwrap();
    let settings: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        settings,
        serde_json::json!({
            "modelProvider": "gemini", "auth": { "type": "gemini-api-key" }
        })
    );
    #[cfg(windows)]
    config_runtime_paths::windows_private_dir::open_credential_file(&path, false).unwrap();
    assert!(first.config().args.iter().all(|arg| !arg.contains(token.as_str())));
    assert_eq!(first.config().env["GEMINI_API_KEY"], token);
    assert_eq!(first.config().env["GOOGLE_GEMINI_BASE_URL"], ENDPOINT);
    assert!(first.config().env.contains_key(acp_client::CONNECTION_RELAY_ENV));
    assert_eq!(first.session_model_id.as_deref(), Some("gemini-3.1-pro"));
    drop(first);

    let mut resumed = profile(root.path(), "session");
    configure(&mut resumed, ENDPOINT).unwrap();
    assert_eq!(Path::new(&resumed.config().args[2]), state.as_path());
    assert_ne!(resumed.config().env["GEMINI_API_KEY"], token);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    drop(resumed);
    fs::write(&path, b"changed").unwrap();
    assert!(configure(&mut profile(root.path(), "session"), ENDPOINT).is_err());
}

#[test]
fn antigravity_rejects_external_relay_before_creating_private_state() {
    let root = tempfile::tempdir().unwrap();
    let mut profile = profile(root.path(), "session");
    assert!(configure(&mut profile, "https://example.test").is_err());
    assert!(!root.path().join("acp-antigravity-state").exists());
    assert!(!profile.config().env.contains_key("GEMINI_API_KEY"));
}

#[test]
fn antigravity_launch_projects_selected_skills_into_its_extra_directory() {
    use crate::acp::skill_mounts::{MountedSkills, antigravity::publish};
    use acp_types::SessionSkillMount;

    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("skills source").join("fixture");
    fs::create_dir_all(&source).unwrap();
    let skill = "---\nname: example\ndescription: Fixture skill\n---\nFixture body.\n";
    fs::write(source.join("SKILL.md"), skill).unwrap();
    let view = MountedSkills::prepare(
        &[SessionSkillMount { name: "fixture".into(), path: source.to_str().unwrap().into() }],
        root.path(),
        "session",
        &Default::default(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let mut profile = profile(root.path(), "session");
    configure(&mut profile, ENDPOINT).unwrap();
    publish(&mut profile, &view).unwrap();

    let args = &profile.config().args;
    assert_eq!(args[5], "--add-dir");
    let scanner = Path::new(&args[6]);
    assert_eq!(scanner, profile.directory().join("customizations"));
    assert_eq!(fs::read_to_string(scanner.join(".agents/skills/fixture/SKILL.md")).unwrap(), skill);
    assert!(!root.path().join(".agents").exists());
}

#[cfg(windows)]
#[test]
fn windows_antigravity_rejects_namespace_with_inherited_acl() {
    let root = tempfile::tempdir().unwrap();
    let namespace = root.path().join("acp-antigravity-state");
    fs::create_dir(&namespace).unwrap();
    assert!(configure(&mut profile(root.path(), "session"), ENDPOINT).is_err());
    assert_eq!(fs::read_dir(namespace).unwrap().count(), 0);
}
