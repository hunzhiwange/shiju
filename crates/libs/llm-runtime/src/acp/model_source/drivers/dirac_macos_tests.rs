use std::{
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};

use agent_config::schema::AcpAgentConfig;
use model_protocols::ModelProtocol;
use model_transport::RelayIdentity;
use model_types::ApiInfo;

use super::{AcpLaunchProfile, configure};

const ENDPOINT: &str = "http://127.0.0.1:12345";

fn profile(state_root: &Path, session: &str, config: &AcpAgentConfig) -> AcpLaunchProfile {
    let mut profile = AcpLaunchProfile::new(
        config,
        RelayIdentity {
            tenant: vw_api_transport::TenantScope::default(),
            project: "fixture-project".into(),
            session: session.into(),
            provider: "fixture-provider".into(),
            model: "fixture-model".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.state_root = Some(state_root.to_owned());
    profile.model_supports_tool_call = true;
    profile
}

fn config() -> AcpAgentConfig {
    AcpAgentConfig { command: "dirac".into(), args: vec!["--acp".into()], ..Default::default() }
}

#[test]
fn acp_macos_dirac_uses_chat_independently_of_upstream_protocol() {
    for adapter in ["openai-compatible", "openai-responses"] {
        let api = ApiInfo {
            id: "dirac-fixture".into(),
            url: format!("{ENDPOINT}/v1"),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("dirac", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn acp_macos_dirac_configures_private_state_and_revokes_its_launch_token_on_drop() {
    let root = tempfile::tempdir().unwrap();
    let mut first = profile(root.path(), "first", &config());
    let mut second = profile(root.path(), "second", &config());
    configure(&mut first, ENDPOINT).unwrap();
    configure(&mut second, ENDPOINT).unwrap();

    let env = &first.config().env;
    let state = Path::new(&env["DIRAC_DIR"]);
    assert_eq!(state.parent().unwrap(), root.path().join("acp-dirac-state"));
    assert_ne!(state, Path::new(&second.config().env["DIRAC_DIR"]));
    assert_eq!(env["DIRAC_DIR"], env["DIRAC_DATA_DIR"]);
    assert_eq!(env["DIRAC_PROVIDER"], "openai");
    assert_eq!(env["DIRAC_MODEL"], "fixture-model");
    assert_eq!(env["DIRAC_BASE_URL"], format!("{ENDPOINT}/v1"));
    assert_eq!(env["HTTPS_PROXY"], "");
    assert_eq!(env["NODE_OPTIONS"], "");
    assert_eq!(env["NO_PROXY"], "127.0.0.1,localhost");
    assert_eq!(first.config().args, ["--acp", "--config", &env["DIRAC_DIR"]]);
    for directory in [state.parent().unwrap(), state] {
        assert_eq!(directory.symlink_metadata().unwrap().permissions().mode() & 0o777, 0o700);
    }
    let binding = first.binding.clone();
    assert!(binding.accepts(&env["DIRAC_API_KEY"], binding.identity()));
    assert!(!second.binding.accepts(&env["DIRAC_API_KEY"], second.binding.identity()));
    drop(first);
    assert!(!binding.accepts(binding.bearer_token(), binding.identity()));
}

#[test]
fn acp_macos_dirac_rejects_non_loopback_and_redirected_state() {
    let root = tempfile::tempdir().unwrap();
    let mut launch = profile(root.path(), "redirect", &config());
    assert!(configure(&mut launch, "http://localhost:12345").is_err());
    let state = root.path().join("acp-dirac-state");
    assert!(!state.exists());

    let redirected = tempfile::tempdir().unwrap();
    symlink(redirected.path(), state).unwrap();
    assert!(configure(&mut launch, ENDPOINT).is_err());
    assert!(!launch.config().env.contains_key("DIRAC_API_KEY"));
    assert_eq!(launch.config().args, ["--acp"]);
}

#[cfg(target_arch = "x86_64")]
#[test]
fn acp_macos_dirac_intel_keeps_client_model_source_gated() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    assert_eq!(
        super::super::capabilities("dirac"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
}
