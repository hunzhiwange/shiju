use super::{AcpLaunchProfile, configure};
use agent_config::schema::AcpAgentConfig;
use model_transport::RelayIdentity;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

const RELAY: &str = "http://127.0.0.1:12345/";

#[test]
fn acp_linux_amp_acp_install_candidate_does_not_enable_model_or_skill_capabilities() {
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(super::super::capabilities("amp-acp").contains(
            &AcpModelSourceCapability::Unsupported {
                source,
                reason: AcpModelSourceRejectionReason::UnsupportedCli,
            },
        ));
    }
    let error = crate::acp::model_source::validate_linux_session_model_target("amp-acp").unwrap_err();
    assert!(error.to_string().contains("no verified Linux session_model launch"));
    assert!(crate::acp::skill_mounts::validate("amp-acp", true).is_err());
}

fn profile() -> AcpLaunchProfile {
    let mut profile = AcpLaunchProfile::new(
        &AcpAgentConfig::default(),
        RelayIdentity {
            tenant: Default::default(),
            project: "amp-linux-test".into(),
            session: "session".into(),
            provider: "fixture".into(),
            model: "model".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.model_supports_tool_call = true;
    profile
}

#[test]
fn acp_linux_amp_acp_rejects_redirected_state_ancestor_before_publishing_credentials() {
    let mut profile = profile();
    let fixture = tempfile::tempdir().unwrap();
    let real = fixture.path().join("real");
    fs::create_dir_all(real.join("state")).unwrap();
    let link = fixture.path().join("redirected");
    symlink(&real, &link).unwrap();
    profile.state_root = Some(link.join("state"));

    let error = configure(&mut profile, RELAY).unwrap_err();
    assert!(error.to_string().contains("insecure ACP directory ancestor"));
    assert!(!real.join("state/acp-amp-state").exists());
    assert!(!profile.config().env.contains_key("SHIJU_AMP_RELAY_TOKEN"));
}

#[test]
fn acp_linux_amp_acp_reuses_private_state_and_rejects_special_permission_bits() {
    let fixture = tempfile::tempdir().unwrap();
    let mut first = profile();
    first.state_root = Some(fixture.path().into());
    configure(&mut first, RELAY).unwrap();
    let state = std::path::PathBuf::from(&first.config().env["AMP_ACP_STATE_DIR"]);
    assert_eq!(fs::metadata(&state).unwrap().permissions().mode() & 0o7777, 0o700);
    let marker = state.join("thread-marker");
    fs::write(&marker, "resume").unwrap();
    drop(first);

    let mut resumed = profile();
    resumed.state_root = Some(fixture.path().into());
    configure(&mut resumed, RELAY).unwrap();
    assert_eq!(
        std::path::Path::new(&resumed.config().env["AMP_ACP_STATE_DIR"]),
        state.as_path()
    );
    assert_eq!(fs::read_to_string(marker).unwrap(), "resume");

    fs::set_permissions(&state, fs::Permissions::from_mode(0o1700)).unwrap();
    let mut unsafe_profile = profile();
    unsafe_profile.state_root = Some(fixture.path().into());
    let error = configure(&mut unsafe_profile, RELAY).unwrap_err();
    assert!(error.to_string().contains("insecure Amp state directory"));
    assert!(!unsafe_profile.config().env.contains_key("SHIJU_AMP_RELAY_TOKEN"));
}
