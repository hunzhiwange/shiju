use super::{ensure_private_directory, verify_windows_launch};
use agent_config::schema::AcpAgentConfig;
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_dirac_uses_chat_for_both_connection_contracts() {
    for (adapter, url) in [
        ("openai-compatible", "https://example.invalid/v1/chat/completions"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = ApiInfo {
            id: "fixture-dirac-model".into(),
            adapter: adapter.into(),
            url: url.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("dirac", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_dirac_keeps_model_sources_gated_while_runtime_is_pending() {
    let capabilities = super::super::capabilities("dirac");
    for source in [Source::SessionModel, Source::CliLocal] {
        assert!(capabilities.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
    }
}

#[test]
fn windows_dirac_rejects_npx_and_unreviewed_native_entry() {
    let mut config = AcpAgentConfig {
        command: "npx".into(),
        args: vec!["-y".into(), "dirac-cli@0.5.24".into(), "--acp".into()],
        env: Default::default(),
    };
    assert_eq!(
        verify_windows_launch(&config).unwrap_err().to_string(),
        "Dirac custom launch arguments are not verified"
    );
    let root = tempfile::tempdir().unwrap();
    config.command = root.path().join("dirac.exe").to_str().unwrap().into();
    config.args = vec!["--acp".into()];
    assert!(verify_windows_launch(&config).is_err());
}

#[test]
fn windows_dirac_private_state_is_reusable_and_preserves_existing_files() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("acp-dirac-state");
    let session = state.join("fixture-model");
    ensure_private_directory(&state).unwrap();
    ensure_private_directory(&session).unwrap();

    let file = session.join("shiju-mounted-fixture");
    std::fs::write(&file, b"marker").unwrap();
    ensure_private_directory(&session).unwrap();
    assert!(ensure_private_directory(&file).is_err());
    assert_eq!(std::fs::read(file).unwrap(), b"marker");
}
