use super::super::{capabilities, source_protocol};
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_deepagents_uses_chat_for_both_connection_protocols() {
    for (id, adapter, url) in [
        (
            "fixture-deepagents-chat",
            "openai-compatible",
            "https://example.invalid/v1/chat/completions",
        ),
        ("gpt-6.1-sol", "openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api =
            ApiInfo { id: id.into(), adapter: adapter.into(), url: url.into(), protocols: None };
        assert_eq!(source_protocol("deepagents", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_deepagents_keeps_both_model_sources_closed_after_install_review() {
    let advertised = capabilities("deepagents");
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            advertised
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        let error = acp_agent_registry::verify_windows_acp_launch(
            "deepagents",
            "deepagents-acp",
            &[],
            session_model,
        )
        .unwrap_err();
        assert_eq!(error, "Windows ACP has no reviewed launch for the selected model source");
    }
}

#[test]
fn windows_deepagents_private_settings_bind_only_the_host_model_and_workspace() {
    let workspace = tempfile::tempdir().unwrap();
    let reference = format!("vw-session-model:{}", "a".repeat(64));
    let settings = super::windows_launch_settings(
        "selected-model",
        &reference,
        workspace.path().to_str().unwrap(),
    )
    .unwrap();
    assert_eq!(settings["model"], "selected-model");
    assert_eq!(settings["reference"], reference);
    assert_eq!(settings.as_object().unwrap().len(), 3);
    assert_eq!(settings["workspace"], serde_json::json!(workspace.path().canonicalize().unwrap()));
    for model in ["", "other model", "id=override", "id\0suffix", "id\nsuffix"] {
        assert!(
            super::windows_launch_settings(model, &reference, workspace.path().to_str().unwrap())
                .is_err()
        );
    }
    assert!(
        super::windows_launch_settings(
            "selected-model",
            "stale",
            workspace.path().to_str().unwrap()
        )
        .is_err()
    );
    assert!(super::windows_launch_settings("selected-model", &reference, "relative").is_err());
}
