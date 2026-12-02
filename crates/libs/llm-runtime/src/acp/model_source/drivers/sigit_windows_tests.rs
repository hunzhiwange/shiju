use super::ensure_private_directory;
use model_protocols::ModelProtocol;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource::{CliLocal, SessionModel},
    AcpModelSourceCapability::Unsupported,
    AcpModelSourceRejectionReason::UnsupportedCli,
};

#[test]
fn windows_sigit_chat_wire_does_not_enable_model_sources() {
    for (adapter, url) in [
        ("openai-compatible", "https://example.invalid/v1/chat/completions"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = serde_json::from_value(serde_json::json!({
            "id": "sigit-fixture",
            "adapter": adapter,
            "url": url,
        }))
        .unwrap();
        assert_eq!(super::super::source_protocol("sigit", &api).unwrap(), ModelProtocol::Chat);
    }
    assert_eq!(
        super::super::capabilities("sigit"),
        vec![
            Unsupported { source: SessionModel, reason: UnsupportedCli },
            Unsupported { source: CliLocal, reason: UnsupportedCli },
        ]
    );
}

#[test]
fn windows_sigit_state_directory_reuses_private_dacl_and_rejects_file() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("acp-sigit-state");
    let session = state.join("fixture-session");

    ensure_private_directory(&state).unwrap();
    ensure_private_directory(&session).unwrap();
    std::fs::write(session.join("session.json"), b"fixture").unwrap();

    ensure_private_directory(&session).unwrap();
    assert_eq!(
        std::fs::read(session.join("session.json")).unwrap().as_slice(),
        b"fixture"
    );

    let occupied = state.join("occupied");
    std::fs::write(&occupied, b"keep").unwrap();
    assert!(ensure_private_directory(&occupied).is_err());
    assert_eq!(std::fs::read(&occupied).unwrap().as_slice(), b"keep");
}
