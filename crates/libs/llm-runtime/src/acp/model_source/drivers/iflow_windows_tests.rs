use super::{
    super::{capabilities, source_protocol},
    verify_windows_history,
};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use std::{fs, path::PathBuf};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_iflow_client_protocol_is_chat_for_both_connection_types() {
    for (id, adapter, url) in [
        (
            "deepseek-v4.1-flash-1017",
            "openai-compatible",
            "https://example.invalid/v1/chat/completions",
        ),
        ("gpt-6.1-sol", "openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api =
            ApiInfo { id: id.into(), adapter: adapter.into(), url: url.into(), protocols: None };
        assert_eq!(source_protocol("iflow", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_iflow_requires_reviewed_artifacts_for_both_model_sources() {
    let advertised = capabilities("iflow");
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            advertised
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        let error = acp_agent_registry::verify_windows_acp_launch(
            "iflow",
            "node.exe",
            &["bundle/entry.js".into(), "--experimental-acp".into()],
            session_model,
        )
        .unwrap_err();
        assert_eq!(error, "当前 Windows 架构暂无受审 ACP 托管制品");
    }
}

#[test]
fn windows_iflow_history_keeps_each_session_in_its_own_private_directory() {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let fixture = tempfile::tempdir_in(parent).unwrap();
    let root = fixture.path().join("shiju-acp-iflow-history");
    let first = root.join("a".repeat(64));
    let second = root.join("b".repeat(64));

    verify_windows_history(&root, &first).unwrap();
    fs::write(first.join("session.json"), b"fixture history").unwrap();
    verify_windows_history(&root, &second).unwrap();
    verify_windows_history(&root, &first).unwrap();
    assert_eq!(fs::read(first.join("session.json")).unwrap(), b"fixture history");
    assert_eq!(fs::read_dir(second).unwrap().count(), 0);
}

#[test]
fn windows_iflow_history_rejects_existing_inherited_dacls() {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let fixture = tempfile::tempdir_in(parent).unwrap();
    let root = fixture.path().join("shiju-acp-iflow-history");
    let history = root.join("a".repeat(64));

    fs::create_dir(&root).unwrap();
    assert!(verify_windows_history(&root, &history).is_err());
    assert!(!history.exists());
    fs::remove_dir(&root).unwrap();

    super::super::super::windows_private_dir::create_or_verify(&root).unwrap();
    fs::create_dir(&history).unwrap();
    fs::write(history.join("session.json"), b"untouched").unwrap();
    assert!(verify_windows_history(&root, &history).is_err());
    assert_eq!(fs::read(history.join("session.json")).unwrap(), b"untouched");
}
