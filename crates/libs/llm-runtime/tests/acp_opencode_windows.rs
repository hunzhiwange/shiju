#![cfg(all(windows, target_env = "msvc", any(target_arch = "x86_64", target_arch = "aarch64")))]

use llm_runtime::acp::model_source::drivers::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn opencode_selects_responses_or_chat_from_the_model_configuration() {
    for (adapter, path, protocol) in [
        ("openai-responses", "responses", ModelProtocol::Responses),
        ("openai-compatible", "chat/completions", ModelProtocol::Chat),
    ] {
        let api = ApiInfo {
            id: "opencode-windows-fixture".into(),
            adapter: adapter.into(),
            url: format!("https://example.invalid/v1/{path}"),
            protocols: None,
        };
        assert_eq!(source_protocol("opencode", &api).unwrap(), protocol);
    }
}

#[test]
fn opencode_windows_model_sources_remain_gated_before_launch() {
    let agent = "opencode";
    let advertised = capabilities(agent);
    let args = ["acp", "--hostname", "127.0.0.1", "--port", "0", "--no-mdns"].map(str::to_owned);
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            advertised
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch(
                agent,
                "opencode.exe",
                &args,
                session_model
            )
            .unwrap_err(),
            "Windows ACP has no reviewed launch for the selected model source"
        );
    }
}
