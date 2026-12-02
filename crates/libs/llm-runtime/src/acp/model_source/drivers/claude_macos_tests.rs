use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_macos_claude_keeps_messages_as_the_client_protocol() {
    for adapter in ["anthropic", "openai-responses"] {
        let api = ApiInfo {
            id: "claude-bound-fixture".into(),
            url: "http://127.0.0.1:1/v1".into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("claude", &api).unwrap(), ModelProtocol::Messages);
    }
}

#[test]
fn acp_macos_claude_keeps_session_model_limited_to_apple_silicon() {
    let managed = if cfg!(target_arch = "aarch64") {
        Capability::Supported { source: Source::SessionModel }
    } else {
        Capability::Unsupported { source: Source::SessionModel, reason: Reason::UnsupportedCli }
    };
    assert_eq!(
        super::super::capabilities("claude"),
        vec![managed, Capability::Supported { source: Source::CliLocal }]
    );
}
