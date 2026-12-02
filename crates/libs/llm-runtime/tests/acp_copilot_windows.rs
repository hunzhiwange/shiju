#![cfg(windows)]

use llm_runtime::acp::model_source::drivers::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn copilot_uses_the_native_chat_and_messages_protocols() {
    for (adapter, path, protocol) in [
        ("openai-compatible", "chat/completions", ModelProtocol::Chat),
        ("anthropic", "messages", ModelProtocol::Messages),
    ] {
        let api = ApiInfo {
            id: "copilot-windows-fixture".into(),
            adapter: adapter.into(),
            url: format!("https://example.invalid/v1/{path}"),
            protocols: None,
        };
        assert_eq!(source_protocol("copilot", &api).unwrap(), protocol);
    }
}

#[test]
fn copilot_rejects_responses_with_either_openai_adapter() {
    for adapter in ["openai-responses", "openai-compatible"] {
        let api = ApiInfo {
            id: "copilot-windows-fixture".into(),
            adapter: adapter.into(),
            url: "https://example.invalid/v1/responses".into(),
            protocols: None,
        };
        assert!(source_protocol("copilot", &api).is_err());
    }
}

#[test]
fn copilot_windows_session_model_remains_gated_before_launch() {
    let agent = "copilot";
    assert!(capabilities(agent).contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    let args = ["--acp".into(), "--stdio".into(), "--no-auto-update".into()];
    assert_eq!(
        acp_agent_registry::verify_windows_acp_launch(agent, "copilot.exe", &args, true)
            .unwrap_err(),
        "Windows ACP has no reviewed launch for the selected model source"
    );
}
