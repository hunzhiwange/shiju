use super::ensure_windows_private_history;
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use std::{fs, path::PathBuf};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_codex_uses_responses_independently_of_the_upstream_protocol() {
    for (adapter, endpoint) in [
        ("openai-responses", "/v1/responses"),
        ("openai-compatible", "/v1/chat/completions"),
    ] {
        let api = ApiInfo {
            id: "fixture-codex-model".into(),
            adapter: adapter.into(),
            url: format!("https://example.invalid{endpoint}"),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("codex", &api).unwrap(),
            ModelProtocol::Responses,
        );
    }
}

#[test]
fn windows_codex_rejects_both_model_sources_while_the_artifact_is_pending() {
    assert_eq!(acp_agent_registry::reviewed_agent_command("codex").unwrap(), None);
    let capabilities = super::super::capabilities("codex");
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(capabilities.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch("codex", "codex", &[], session_model)
                .unwrap_err(),
            "当前 Windows 架构暂无受审 ACP 托管制品"
        );
    }
}

fn private_fixture_parent() -> tempfile::TempDir {
    let local_app_data = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    tempfile::tempdir_in(local_app_data).unwrap()
}

#[test]
fn windows_codex_history_reuses_session_state_and_rejects_an_inherited_acl() {
    let parent = private_fixture_parent();
    let root = parent.path().join("history");
    let session = root.join("会话");
    ensure_windows_private_history(&session).unwrap();
    let marker = session.join("marker");
    fs::write(&marker, b"saved").unwrap();
    ensure_windows_private_history(&session).unwrap();
    assert_eq!(fs::read(marker).unwrap(), b"saved");

    let inherited = root.join("inherited");
    fs::create_dir(&inherited).unwrap();
    assert!(ensure_windows_private_history(&inherited).is_err());
}

#[test]
fn windows_codex_history_rejects_an_inherited_root_before_creating_session_state() {
    let parent = private_fixture_parent();
    let root = parent.path().join("history");
    fs::create_dir(&root).unwrap();
    let session = root.join("session");
    assert!(ensure_windows_private_history(&session).is_err());
    assert!(!session.exists());
}
