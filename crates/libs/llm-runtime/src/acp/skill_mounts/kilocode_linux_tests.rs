use crate::acp::{model_source, skill_mounts};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
};

#[test]
fn acp_linux_kilocode_registers_model_only_on_supported_gnu_targets() {
    let registered = cfg!(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")));
    assert_eq!(model_source::drivers::linux_driver("kilocode").is_some(), registered);
    assert_eq!(model_source::validate_linux_session_model_target("kilocode").is_ok(), registered);
    // A registered driver still requires an installed fixed artifact and trusted bwrap.
    let caps = model_source::drivers::capabilities("kilocode");
    assert!(caps.contains(&Capability::Supported { source: Source::CliLocal }));
    assert!(skill_mounts::validate("kilocode", true).is_err());
    assert!(skill_mounts::validate("kilocode", false).is_ok());
}

#[test]
fn acp_linux_kilocode_never_falls_back_to_an_unreviewed_executable() {
    let root = tempfile::tempdir().unwrap();
    let installed = root.path().join(
        "config/acp-runtime/kilocode-7.8.18-model-source-linux-v4/reviewed/kilocode",
    );
    for command in [installed.to_str().unwrap(), "kilocode", "kilo"] {
        for args in [vec!["acp".into()], vec!["acp".into(), "--pure".into()]] {
            assert!(model_source::verify_session_model_launch("kilocode", command, &args).is_err());
        }
    }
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
