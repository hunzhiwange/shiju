use model_protocols::ModelProtocol;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource::{CliLocal, SessionModel},
    AcpModelSourceCapability::{Supported, Unsupported},
    AcpModelSourceRejectionReason::UnsupportedCli,
};

use super::super::{capabilities, source_protocol};

#[test]
fn acp_macos_openclaw_advertises_only_reviewed_model_sources() {
    let managed = if cfg!(target_arch = "aarch64") {
        Supported { source: SessionModel }
    } else {
        Unsupported { source: SessionModel, reason: UnsupportedCli }
    };
    assert_eq!(capabilities("openclaw"), vec![managed, Supported { source: CliLocal }]);
}

#[test]
fn acp_macos_openclaw_keeps_chat_as_the_client_protocol() {
    for (adapter, url) in [
        ("openai-compatible", "https://example.invalid/v1/chat/completions"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = serde_json::from_value(serde_json::json!({
            "id": "fixture-model",
            "adapter": adapter,
            "url": url,
        }))
        .unwrap();
        assert_eq!(source_protocol("openclaw", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn acp_macos_openclaw_preserves_only_the_pinned_browse_update_guard() {
    use super::preserves_managed_browse_update_guard;
    use agent_client_protocol::{EnvVariable, McpServerStdio};

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let version = root.join("v0.1.5");
    std::fs::create_dir(&version).unwrap();
    let command = version.join("browse");
    std::fs::write(&command, "").unwrap();
    let server = McpServerStdio::new("browse", &command)
        .args(vec!["mcp".into()])
        .env(vec![EnvVariable::new("OPENCODE_BROWSER_AUTO_UPDATE", "off")]);
    assert_eq!(
        preserves_managed_browse_update_guard(&server, &root),
        cfg!(target_arch = "aarch64")
    );
    for env in [
        vec![EnvVariable::new("OPENCODE_BROWSER_AUTO_UPDATE", "on")],
        vec![EnvVariable::new("PATH", "fixture")],
        vec![server.env[0].clone(), EnvVariable::new("PATH", "fixture")],
    ] {
        assert!(!preserves_managed_browse_update_guard(&server.clone().env(env), &root));
    }
    assert!(!preserves_managed_browse_update_guard(&server.clone().args(vec!["other".into()]), &root));
    assert!(!preserves_managed_browse_update_guard(&server, &root.join("other")));
}
