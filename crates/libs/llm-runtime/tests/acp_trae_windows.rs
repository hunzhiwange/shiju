#![cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]

use llm_runtime::acp::model_source::drivers::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn trae_uses_chat_wire_protocol_independent_of_the_upstream_adapter() {
    for adapter in ["openai-compatible", "openai-responses"] {
        let api = ApiInfo {
            id: "trae-windows-fixture".into(),
            adapter: adapter.into(),
            url: "https://example.invalid/v1".into(),
            protocols: None,
        };
        assert_eq!(source_protocol("trae", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn trae_stock_windows_entry_cannot_launch_either_managed_model_source() {
    let available = capabilities("trae");
    let args = ["acp".into(), "serve".into()];
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            available.contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch(
                "trae",
                "trae-cli.exe",
                &args,
                session_model,
            )
            .unwrap_err(),
            "Windows ACP has no reviewed launch for the selected model source"
        );
    }
}
