#![cfg(all(windows, target_env = "msvc", any(target_arch = "x86_64", target_arch = "aarch64")))]

use llm_runtime::acp::model_source::drivers::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn qoder_uses_chat_even_for_a_responses_connection() {
    for (adapter, path) in
        [("openai-compatible", "chat/completions"), ("openai-responses", "responses")]
    {
        let api = ApiInfo {
            id: "qoder-windows-fixture".into(),
            adapter: adapter.into(),
            url: format!("https://example.invalid/v1/{path}"),
            protocols: None,
        };
        assert_eq!(source_protocol("qoder", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn qoder_installable_artifact_does_not_authorize_model_source_launch() {
    let advertised = capabilities("qoder");
    let args = ["--acp".to_owned()];
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            advertised
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch(
                "qoder",
                "qodercli.exe",
                &args,
                session_model,
            )
            .unwrap_err(),
            "Windows ACP has no reviewed launch for the selected model source"
        );
    }
}
