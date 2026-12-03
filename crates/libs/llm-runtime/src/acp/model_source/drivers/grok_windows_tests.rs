use model_protocols::ModelProtocol;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_grok_keeps_both_model_sources_gated() {
    let capabilities = super::super::capabilities("grok");
    for source in [Source::SessionModel, Source::CliLocal] {
        assert!(
            capabilities
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
    }
}

#[test]
fn windows_grok_client_protocol_stays_chat_for_responses_upstream() {
    let api = model_types::ApiInfo {
        id: "gpt-6.1-sol".into(),
        adapter: "openai-responses".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    };
    assert_eq!(super::super::source_protocol("grok", &api).unwrap(), ModelProtocol::Chat);
}

fn private_root() -> config_runtime_paths::windows_private_dir::PrivateTempDir {
    let parent = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    config_runtime_paths::windows_private_dir::PrivateTempDir::new_in(&parent, "shiju-grok-test-")
        .unwrap()
}

#[test]
fn windows_grok_private_history_survives_reopen_without_acl_repair() {
    let root = private_root();
    let home = root.path().join("中文会话");
    drop(super::windows::private_directory(&home).unwrap());
    std::fs::write(home.join("history"), b"session history").unwrap();
    drop(super::windows::private_directory(&home).unwrap());
    assert_eq!(std::fs::read(home.join("history")).unwrap(), b"session history");
    let inherited = root.path().join("inherited");
    std::fs::create_dir(&inherited).unwrap();
    assert!(super::windows::private_directory(&inherited).is_err());
    assert_eq!(std::fs::read_dir(inherited).unwrap().count(), 0);
}

#[test]
fn windows_grok_pins_every_python_loader_input_and_refuses_tampering() {
    use sha2::{Digest, Sha256};
    let root = private_root();
    let mut artifact = super::windows::artifact("x86_64").unwrap();
    // Keep the audited file set, replacing only bytes at the external artifact boundary.
    for (name, digest) in &mut artifact.files {
        std::fs::write(root.path().join(name), name.as_bytes()).unwrap();
        *digest = hex::encode(Sha256::digest(name.as_bytes()));
    }
    let (directory, files) = super::windows::verify_python(root.path(), &artifact).unwrap();
    assert_eq!(files.len(), artifact.files.len());
    assert!(std::fs::write(root.path().join("python312.dll"), b"modified").is_err());
    assert!(
        std::fs::rename(root.path().join("python.exe"), root.path().join("other.exe")).is_err()
    );
    drop(files);
    drop(directory);
    std::fs::write(root.path().join("python312.dll"), b"modified").unwrap();
    assert!(super::windows::verify_python(root.path(), &artifact).is_err());
    std::fs::write(root.path().join("python312.dll"), b"python312.dll").unwrap();
    std::fs::write(root.path().join("sitecustomize.py"), b"unreviewed import").unwrap();
    assert!(super::windows::verify_python(root.path(), &artifact).is_err());
}

#[test]
fn windows_grok_python_rejects_hard_linked_inputs_and_unreviewed_architectures() {
    use sha2::{Digest, Sha256};
    let root = private_root();
    let mut artifact = super::windows::artifact("aarch64").unwrap();
    artifact.files = [("python.exe".into(), hex::encode(Sha256::digest(b"fixture")))].into();
    let path = root.path().join("python.exe");
    std::fs::write(&path, b"fixture").unwrap();
    let alias = root.path().with_extension("alias");
    std::fs::hard_link(&path, &alias).unwrap();
    assert!(super::windows::verify_python(root.path(), &artifact).is_err());
    std::fs::remove_file(alias).unwrap();
    assert!(super::windows::artifact("i686").is_err());
}

#[test]
fn windows_grok_profile_rejects_overrides_and_unpinned_entry_before_request_material() {
    use agent_config::schema::AcpAgentConfig;
    for command in ["grok", "grok.exe", "npx"] {
        let config = AcpAgentConfig {
            command: command.into(),
            args: vec!["agent".into(), "stdio".into()],
            ..Default::default()
        };
        assert!(super::windows::validate_launch(&config).is_err());
    }
    let config = AcpAgentConfig {
        command: "grok.exe".into(),
        args: vec!["agent".into(), "stdio".into()],
        env: [("PYTHONPATH".into(), "untrusted".into())].into(),
    };
    assert_eq!(
        super::windows::validate_launch(&config).unwrap_err().to_string(),
        "Windows Grok requires a gateway-owned launch environment"
    );
}
