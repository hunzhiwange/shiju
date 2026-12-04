use super::*;

#[cfg(windows)]
#[test]
fn windows_harn_rejects_selected_skills_without_a_reviewed_mount() {
    assert!(super::super::validate("harn", false).is_ok());
    let error = super::super::validate("harn", true).unwrap_err();
    assert!(error.to_string().contains("harn: no verified Windows skill directory mount"));
}

#[derive(Clone)]
struct Fixture(std::path::PathBuf);

impl SkillLease for Fixture {
    fn fingerprint(&self) -> &str {
        "fixture"
    }
    fn root(&self) -> &Path {
        &self.0
    }
    fn validate(&self) -> Result<(), Error> {
        Ok(())
    }

    fn snapshot(&self, destination: &Path) -> Result<(), Error> {
        std::fs::create_dir_all(destination.join("selected"))
            .map_err(super::super::super::to_api_error)?;
        std::fs::write(destination.join("selected/SKILL.md"), "selected")
            .map_err(super::super::super::to_api_error)
    }
}

#[test]
fn acp_skill_coexistence_harn_uses_only_request_selection() {
    let root = tempfile::tempdir().unwrap();
    let native_only = root.path().join("baseline");
    let mounted = root.path().join("mounted");
    std::fs::create_dir(&native_only).unwrap();
    std::fs::create_dir(&mounted).unwrap();
    let selected = Fixture(root.path().join("view"));

    assert!(selection(&native_only, false, Some(&selected)).is_err());
    assert!(selection::<Fixture>(&native_only, false, None).unwrap().is_empty());
    let baseline = selection::<Fixture>(&native_only, true, None).unwrap();
    assert!(!baseline.contains_key("SHIJU_HARN_SELECTED_VIEW"));
    assert!(!Path::new(&baseline["SHIJU_HARN_SKILL_ROOT"]).join("selected").exists());

    let env = selection(&mounted, true, Some(&selected)).unwrap();
    assert_eq!(Path::new(&env["SHIJU_HARN_SELECTED_VIEW"]), selected.root());
    let snapshot = Path::new(&env["SHIJU_HARN_SKILL_ROOT"]);
    assert_eq!(
        std::fs::read_to_string(snapshot.join("selected/selected/SKILL.md")).unwrap(),
        "selected"
    );
    assert_ne!(&env["SHIJU_HARN_SKILL_ROOT"], &baseline["SHIJU_HARN_SKILL_ROOT"]);
}

#[cfg(target_os = "linux")]
#[test]
fn harn_linux_read_only_worker_keeps_only_the_launch_reference() {
    use crate::acp::model_source::profile::{launch_reference, REFERENCE_ENV};

    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:harn".into(),
        provider: "fixture".into(),
        model: "model".into(),
        generation: 0,
    };
    let reference = launch_reference(&identity).unwrap();
    let mut ordinary = AcpLaunchProfile::new(&Default::default(), identity.clone()).unwrap();
    ordinary.isolate_connection_environment();
    assert_eq!(ordinary.config().env[acp_client::CONNECTION_RELAY_ENV], "1");

    let mut profile = AcpLaunchProfile::new(&Default::default(), identity).unwrap();
    profile.harn_linux_session = Some(acp_client::HarnLinuxSession::new(
        reference.clone(),
        std::sync::Arc::new(|_, _, _| unreachable!("the Worker is not started by this test")),
    ));
    profile.isolate_connection_environment();
    configure::<Fixture>(&mut profile, true, None).unwrap();
    assert_eq!(profile.config().env, HashMap::from([(REFERENCE_ENV.into(), reference)]));
    assert!(!profile.directory().join("skill-roots").exists());

    let selected = Fixture(profile.directory().join("unused-view"));
    let error = configure(&mut profile, true, Some(&selected)).unwrap_err();
    assert!(error.to_string().contains("does not support skill mounts"));
}
