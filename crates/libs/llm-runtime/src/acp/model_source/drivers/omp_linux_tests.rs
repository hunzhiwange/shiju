use super::{AcpLaunchProfile, LINUX_SANDBOX_UNAVAILABLE, configure};
use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};

#[test]
fn acp_linux_omp_keeps_managed_capabilities_unavailable() {
    assert!(acp_agent_registry::linux_native_only("omp"));
    let capabilities = super::super::capabilities("omp");
    assert!(capabilities.contains(&AcpModelSourceCapability::Supported {
        source: AcpModelSource::CliLocal,
    }));
    assert!(!capabilities.contains(&AcpModelSourceCapability::Supported {
        source: AcpModelSource::SessionModel,
    }));
    assert!(model_source::validate_linux_session_model_target("omp").is_err());
    assert!(skill_mounts::validate("omp", false).is_ok());
    assert!(skill_mounts::validate("omp", true).is_err());
    for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
        assert!(request::validate_linux_session_mcp("omp", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("omp", source, true).is_err());
    }
}

#[test]
fn acp_linux_omp_rejects_managed_launch_before_staging_relay_credentials() {
    let config = agent_config::schema::AcpAgentConfig {
        command: "/unused/omp".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:omp-linux".into(),
        provider: "provider".into(),
        model: "provider/model".into(),
        generation: 0,
    };
    let mut profile = AcpLaunchProfile::new(&config, identity).unwrap();
    let initial_env = profile.config().env.clone();
    let initial_files = std::fs::read_dir(profile.directory()).unwrap().count();
    let error = configure(&mut profile, "http://127.0.0.1:12345/", "/workspace").unwrap_err();
    assert_eq!(error.to_string(), LINUX_SANDBOX_UNAVAILABLE);
    assert_eq!(profile.config().env, initial_env);
    assert_eq!(std::fs::read_dir(profile.directory()).unwrap().count(), initial_files);
    assert!(profile.session_model_id.is_none());
}
