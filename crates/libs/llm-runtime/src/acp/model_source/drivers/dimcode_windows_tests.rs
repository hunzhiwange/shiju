use super::super::super::windows_private_dir;
use super::super::{capabilities, source_protocol};
use super::write_private_config;
use model_protocols::ModelProtocol;
use std::path::PathBuf;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};

#[test]
fn windows_dimcode_client_uses_chat_for_both_upstream_configurations() {
    for (adapter, url) in [
        ("openai-compatible", "https://example.invalid/v1/chat/completions"),
        ("openai-responses", "https://example.invalid/v1/responses"),
    ] {
        let api = model_types::ApiInfo {
            id: "fixture".into(),
            adapter: adapter.into(),
            url: url.into(),
            protocols: None,
        };
        assert_eq!(source_protocol("dimcode", &api).unwrap(), ModelProtocol::Chat);
    }
}

#[test]
fn windows_dimcode_pending_artifact_keeps_both_model_sources_closed() {
    let sources = capabilities("dimcode");
    for source in [AcpModelSource::SessionModel, AcpModelSource::CliLocal] {
        assert!(sources.contains(&AcpModelSourceCapability::Unsupported {
            source,
            reason: AcpModelSourceRejectionReason::UnsupportedCli,
        }));
    }
}

#[test]
fn windows_dimcode_private_provider_is_published_once_and_removed() {
    let local_app_data = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let launch = windows_private_dir::secure_new_temporary_directory(
        &local_app_data,
        "shiju-dimcode-test-",
    )
    .unwrap();
    let home = launch.path().join("v2");
    windows_private_dir::create_or_verify(&home).unwrap();

    let contents = br#"{"providers":[]}"#;
    write_private_config(&home, "providers.json", contents).unwrap();
    let provider = home.join("providers.json");
    windows_private_dir::verify_credential_file(&std::fs::File::open(&provider).unwrap()).unwrap();
    assert!(write_private_config(&home, "providers.json", b"replacement").is_err());
    assert_eq!(std::fs::read(&provider).unwrap().as_slice(), &contents[..]);

    drop(launch);
    assert!(!home.exists());
}
