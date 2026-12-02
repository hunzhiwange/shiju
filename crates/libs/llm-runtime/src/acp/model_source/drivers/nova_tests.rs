#[test]
fn nova_session_model_uses_native_messages() {
    let api = serde_json::from_value(serde_json::json!({
        "id": "selected", "adapter": "openai-compatible", "url": "https://example.invalid/v1"
    }))
    .unwrap();
    assert_eq!(
        super::source_protocol("nova", &api).unwrap(),
        model_protocols::ModelProtocol::Messages
    );
}

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
#[test]
fn acp_macos_nova_intel_keeps_session_model_gated() {
    use crate::acp::source_selection::validate_source_capability;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    let capabilities = super::capabilities("nova");
    assert_eq!(
        capabilities,
        vec![
            Capability::Unsupported { source: Source::SessionModel, reason: Reason::UnsupportedCli },
            Capability::Supported { source: Source::CliLocal },
        ]
    );
    assert_eq!(
        validate_source_capability(&capabilities, Source::SessionModel),
        Err(Reason::UnsupportedCli)
    );
    assert_eq!(validate_source_capability(&capabilities, Source::CliLocal), Ok(()));
}
