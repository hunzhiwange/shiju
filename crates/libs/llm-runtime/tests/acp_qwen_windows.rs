#![cfg(all(windows, target_env = "msvc", any(target_arch = "x86_64", target_arch = "aarch64")))]

use llm_runtime::acp::model_source::drivers::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn qwen_windows_source_protocol_stays_chat() {
    for (adapter, endpoint) in [
        ("openai-compatible", "chat/completions"),
        ("openai-responses", "responses"),
    ] {
        let api = ApiInfo {
            id: "qwen-windows-fixture".into(),
            adapter: adapter.into(),
            url: format!("https://example.invalid/v1/{endpoint}"),
            protocols: None,
        };
        assert_eq!(source_protocol("qwen", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn qwen_windows_installation_does_not_enable_either_model_source() {
    let available = capabilities("qwen");
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            available.contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        let args = ["cli-entry.js".into(), "--acp".into(), "--experimental-skills".into()];
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch("qwen", "node.exe", &args, session_model)
                .unwrap_err(),
            if cfg!(target_arch = "x86_64") {
                "Windows ACP has no reviewed launch for the selected model source"
            } else {
                "当前 Windows 架构暂无受审 ACP 托管制品"
            }
        );
    }
}
