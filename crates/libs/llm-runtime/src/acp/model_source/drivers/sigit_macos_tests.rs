use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use std::os::unix::fs::{PermissionsExt, symlink};

const AGENT: &str = "sigit";

#[test]
fn acp_macos_sigit_uses_chat_for_both_upstream_protocols() {
    for adapter in ["openai-compatible", "openai-responses"] {
        let api = ApiInfo {
            id: "sigit-fixture".into(),
            url: "http://127.0.0.1:1/v1".into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol(AGENT, &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn acp_macos_sigit_rejects_non_private_and_redirected_state() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    super::ensure_private_directory(&state).unwrap();
    assert_eq!(state.metadata().unwrap().permissions().mode() & 0o777, 0o700);

    let redirect = root.path().join("redirect");
    symlink(&state, &redirect).unwrap();
    assert!(super::ensure_private_directory(&redirect).is_err());

    std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(super::ensure_private_directory(&state).is_err());
}

#[cfg(target_arch = "x86_64")]
#[test]
fn acp_macos_sigit_intel_keeps_client_model_source_gated() {
    use crate::acp::source_selection::validate_source_capability;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    let capabilities = super::super::capabilities(AGENT);
    assert_eq!(
        capabilities,
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    assert_eq!(
        validate_source_capability(&capabilities, Source::SessionModel),
        Err(Reason::UnsupportedCli)
    );
    assert_eq!(validate_source_capability(&capabilities, Source::CliLocal), Ok(()));
}
