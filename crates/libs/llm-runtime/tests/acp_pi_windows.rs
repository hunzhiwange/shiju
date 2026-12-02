#![cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]

use llm_runtime::acp::model_source::drivers::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn pi_uses_chat_even_when_the_selected_model_advertises_responses() {
    for (adapter, endpoint) in [
        ("openai-compatible", "chat/completions"),
        ("openai-responses", "responses"),
    ] {
        let api = ApiInfo {
            id: "fixture-pi-model".into(),
            adapter: adapter.into(),
            url: format!("https://example.invalid/v1/{endpoint}"),
            protocols: None,
        };
        assert_eq!(source_protocol("pi", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn pi_windows_rejects_both_sources_without_a_reviewed_runtime() {
    let available = capabilities("pi");
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            available.contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch("pi", "node.exe", &[], session_model)
                .unwrap_err(),
            "当前 Windows 架构暂无受审 ACP 托管制品"
        );
    }
}
