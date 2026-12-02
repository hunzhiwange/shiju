#![cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]

use llm_runtime::acp::model_source::drivers::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn kimi_selects_the_native_protocol_from_the_model_configuration() {
    for (adapter, url, protocol) in [
        ("anthropic", "https://api.kimi.com/coding/v1", ModelProtocol::Messages),
        ("openai-compatible", "https://api.kimi.ai/coding/v1", ModelProtocol::Chat),
        (
            "openai-responses",
            "https://example.invalid/backend-api/codex/responses",
            ModelProtocol::Responses,
        ),
    ] {
        let api = ApiInfo {
            id: "kimi-windows-fixture".into(),
            adapter: adapter.into(),
            url: url.into(),
            protocols: None,
        };
        assert_eq!(source_protocol("kimi", &api).unwrap(), protocol);
    }
}

#[test]
fn kimi_windows_model_sources_remain_gated_before_launch() {
    let agent = "kimi";
    let available = capabilities(agent);
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            available.contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        let args = ["acp".into()];
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch(agent, "kimi.exe", &args, session_model)
                .unwrap_err(),
            "Windows ACP has no reviewed launch for the selected model source"
        );
    }
}
