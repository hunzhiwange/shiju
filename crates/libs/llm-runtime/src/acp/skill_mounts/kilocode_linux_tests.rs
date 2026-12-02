use crate::acp::{model_source, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn acp_linux_kilocode_keeps_private_model_and_selected_skill_gated() {
    assert_eq!(
        model_source::drivers::capabilities("kilocode"),
        vec![
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    assert!(model_source::validate_linux_session_model_target("kilocode").is_err());
    assert!(skill_mounts::validate("kilocode", true).is_err());
    assert!(skill_mounts::validate("kilocode", false).is_ok());
}

#[test]
fn acp_linux_kilocode_rejects_managed_launch_before_executable_lookup() {
    assert!(model_source::drivers::linux_driver("kilocode").is_none());
    let root = tempfile::tempdir().unwrap();
    let installed = root.path().join(
        "config/acp-runtime/kilocode-7.8.18-model-source-linux-v3/reviewed/kilocode",
    );
    for command in [installed.to_str().unwrap(), "kilocode", "kilo"] {
        for args in [vec!["acp".into()], vec!["acp".into(), "--pure".into()]] {
            let error = model_source::verify_session_model_launch("kilocode", command, &args)
                .unwrap_err();
            assert_eq!(error.to_string(), "kilocode: no verified Linux session_model launch");
        }
    }
    // A managed-looking installation path must not fall through to the shared
    // Darwin launcher or create private launch material on an unsupported host.
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn acp_linux_kilocode_uses_chat_regardless_of_upstream_protocol() {
    for endpoint in ["chat/completions", "responses"] {
        let api = serde_json::from_value(serde_json::json!({
            "id": "fixture",
            "adapter": "openai",
            "url": format!("https://example.invalid/v1/{endpoint}"),
        }))
        .unwrap();
        assert_eq!(
            model_source::drivers::source_protocol("kilocode", &api).unwrap(),
            model_protocols::ModelProtocol::Chat
        );
    }
}

#[test]
fn acp_linux_kilocode_keeps_native_access_and_mcp_gated() {
    assert!(acp_client::AcpClient::ensure_desktop_native_access("kilocode", false).is_err());
    assert!(acp_client::AcpClient::ensure_desktop_native_access("kilocode", true).is_ok());
    assert!(
        crate::acp::request::validate_linux_session_mcp("kilocode", Source::CliLocal, true)
            .is_err()
    );
    assert!(
        crate::acp::request::validate_linux_session_mcp("kilocode", Source::SessionModel, true)
            .is_err()
    );
}
