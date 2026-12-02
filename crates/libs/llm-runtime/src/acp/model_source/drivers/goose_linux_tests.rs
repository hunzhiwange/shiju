use crate::acp::{model_source, request, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_goose_install_does_not_advertise_managed_models() {
    assert!(acp_agent_registry::linux_native_only("goose"));
    assert!(super::super::linux_driver("goose").is_none());
    let capabilities = super::super::capabilities("goose");
    assert!(capabilities.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(capabilities.contains(&Capability::Unsupported {
        source: Source::SessionModel,
        reason: Reason::UnsupportedCli,
    }));
    let error = model_source::validate_linux_session_model_target("goose").unwrap_err();
    assert_eq!(error.to_string(), "goose: no verified Linux session_model launch");
}

#[test]
fn acp_linux_goose_explicit_launch_cannot_bypass_managed_model_gate() {
    // Neither the pinned CLI-local entry nor a candidate path is a reviewed
    // session-model host. Supplying the model-lock flag cannot grant that role.
    for arch in ["x86_64", "aarch64"] {
        for command in [
            "goose".to_owned(),
            format!("/fixture/acp-runtime/goose-v1.57.0-linux-{arch}-native/goose"),
            format!("/fixture/goose-candidate/{arch}/runtime/goose"),
        ] {
            for args in [vec!["acp".into()], vec!["acp".into(), "--shiju-model-source".into()]] {
                let error = model_source::verify_session_model_launch("goose", &command, &args)
                    .unwrap_err();
                assert_eq!(error.to_string(), "goose: no verified Linux session_model launch");
            }
        }
    }
}

#[test]
fn acp_linux_goose_native_tools_require_a_current_full_access_grant() {
    let error = acp_client::AcpClient::ensure_desktop_native_access("goose", false).unwrap_err();
    assert!(error.to_string().contains("requires a current full access grant for native tools"));
    assert!(acp_client::AcpClient::ensure_desktop_native_access("goose", true).is_ok());
}

#[test]
fn acp_linux_goose_uses_chat_regardless_of_upstream_protocol() {
    for (adapter, endpoint) in [
        ("openai-compatible", "chat/completions"),
        ("openai", "responses"),
        ("openai-responses", "responses"),
    ] {
        let api = serde_json::from_value(serde_json::json!({
            "id": "fixture",
            "adapter": adapter,
            "url": format!("https://example.invalid/v1/{endpoint}")
        }))
        .unwrap();
        assert_eq!(
            super::super::source_protocol("goose", &api).unwrap(),
            model_protocols::ModelProtocol::Chat
        );
    }
}

#[test]
fn acp_linux_goose_rejects_selected_session_mounts() {
    assert!(skill_mounts::validate("goose", false).is_ok());
    assert!(skill_mounts::validate("goose", true).is_err());
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(request::validate_linux_session_mcp("goose", source, false).is_ok());
        assert!(request::validate_linux_session_mcp("goose", source, true).is_err());
    }
}
