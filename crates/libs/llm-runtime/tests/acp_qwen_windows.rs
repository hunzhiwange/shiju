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
    for (adapter, endpoint) in
        [("openai-compatible", "chat/completions"), ("openai-responses", "responses")]
    {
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
fn qwen_windows_sources_follow_native_reviewed_installation() {
    let available = capabilities("qwen");
    let installed = acp_agent_registry::reviewed_agent_command("qwen").unwrap().is_some();
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../acp-agent-registry/src/managed_runtime/windows/qwen.json"
    ))
    .unwrap();
    let target = &manifest[if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" }];
    for (source, field) in
        [(Source::CliLocal, "cli_local"), (Source::SessionModel, "session_model")]
    {
        let expected = if installed && target[field].as_bool().unwrap() {
            Capability::Supported { source }
        } else {
            Capability::Unsupported { source, reason: Reason::UnsupportedCli }
        };
        assert!(available.contains(&expected));
    }
    let installed = acp_agent_registry::reviewed_agent_command("qwen").unwrap();
    for source in [Source::CliLocal, Source::SessionModel] {
        let expected = if installed.is_some() {
            Capability::Supported { source }
        } else {
            Capability::Unsupported { source, reason: Reason::UnsupportedCli }
        };
        assert!(available.contains(&expected));
    }
}

#[test]
#[ignore = "requires the private reviewed Windows installation"]
fn qwen_windows_installed_managed_chat_source_is_available() {
    let (command, args) = acp_agent_registry::reviewed_agent_command("qwen").unwrap().unwrap();
    acp_agent_registry::verify_windows_acp_installation("qwen", &command, &args).unwrap();
    assert!(capabilities("qwen").contains(&Capability::Supported { source: Source::SessionModel }));
}

#[test]
#[ignore = "requires the current architecture's private reviewed installation"]
fn qwen_windows_installed_native_source_requires_the_complete_node_script_identity() {
    let (command, args) = acp_agent_registry::reviewed_agent_command("qwen").unwrap().unwrap();
    acp_agent_registry::verify_windows_acp_launch("qwen", &command, &args, false).unwrap();
    assert!(acp_access_policy::access_policy::qwen::verified_entry(&command, &args));
    assert!(capabilities("qwen").contains(&Capability::Supported { source: Source::CliLocal }));
    let mut substituted = args.clone();
    substituted[0] = "cli-entry.js".into();
    assert!(
        acp_agent_registry::verify_windows_acp_launch("qwen", &command, &substituted, false)
            .is_err()
    );
    assert!(!acp_access_policy::access_policy::qwen::verified_entry(&command, &substituted));
}
