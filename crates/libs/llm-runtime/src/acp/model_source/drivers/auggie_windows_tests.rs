use super::prepare_history_directory;
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use std::{fs, path::PathBuf};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_auggie_uses_chat_for_both_connection_contracts() {
    for (adapter, url) in [
        ("openai-compatible", "https://example.invalid/v1/chat/completions"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = ApiInfo {
            id: "fixture-auggie-model".into(),
            adapter: adapter.into(),
            url: url.into(),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("auggie", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_auggie_keeps_both_model_sources_gated_while_runtime_is_pending() {
    let capabilities = super::super::capabilities("auggie");
    let args = ["--acp".into()];
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(capabilities.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch("auggie", "auggie", &args, session_model)
                .unwrap_err(),
            "当前 Windows 架构暂无受审 ACP 托管制品"
        );
    }
    assert_eq!(acp_agent_registry::reviewed_agent_command("auggie").unwrap(), None);
}

fn fixture() -> tempfile::TempDir {
    let local_app_data = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    tempfile::tempdir_in(local_app_data).unwrap()
}

#[test]
fn windows_auggie_history_reuses_only_the_matching_session_directory() {
    let root = fixture();
    let first = format!("vw-session-model:{}", "a".repeat(64));
    let second = format!("vw-session-model:{}", "b".repeat(64));

    let history = prepare_history_directory(root.path(), Some(&first)).unwrap();
    fs::write(history.join("marker"), b"existing history").unwrap();
    assert_eq!(prepare_history_directory(root.path(), Some(&first)).unwrap(), history);
    assert_eq!(fs::read(history.join("marker")).unwrap(), b"existing history");
    let other = prepare_history_directory(root.path(), Some(&second)).unwrap();
    assert_ne!(history, other);
    assert_eq!(fs::read_dir(other).unwrap().count(), 0);
}

#[test]
fn windows_auggie_history_rejects_invalid_references_before_creating_state() {
    let root = fixture();
    let invalid = format!("vw-session-model:../{}", "a".repeat(61));
    for reference in [None, Some("short"), Some(invalid.as_str())] {
        assert!(prepare_history_directory(root.path(), reference).is_err());
    }
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn windows_auggie_history_rejects_an_inherited_dacl_without_repairing_it() {
    let root = fixture();
    let state = root.path().join("shiju-acp-auggie-history");
    let reference = "a".repeat(64);
    let launch_reference = format!("vw-session-model:{reference}");
    let history = state.join(reference);

    fs::create_dir(&state).unwrap();
    assert!(prepare_history_directory(root.path(), Some(&launch_reference)).is_err());
    assert!(!history.exists());
    fs::remove_dir(&state).unwrap();

    super::super::super::windows_private_dir::create_or_verify(&state).unwrap();
    fs::create_dir(&history).unwrap();
    fs::write(history.join("marker"), b"unchanged").unwrap();
    assert!(prepare_history_directory(root.path(), Some(&launch_reference)).is_err());
    assert_eq!(fs::read(history.join("marker")).unwrap(), b"unchanged");
    assert!(prepare_history_directory(root.path(), Some(&launch_reference)).is_err());
}
