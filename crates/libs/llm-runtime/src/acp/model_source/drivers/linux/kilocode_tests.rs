use super::linux::write_bound_config;
use crate::acp::model_source::profile::AcpLaunchProfile;
use serde_json::json;
use std::os::unix::fs::MetadataExt;

fn profile() -> AcpLaunchProfile {
    AcpLaunchProfile::new(
        &agent_config::schema::AcpAgentConfig {
            command: "kilocode".into(),
            args: vec!["acp".into(), "--pure".into()],
            ..Default::default()
        },
        model_transport::RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: "session:kilocode".into(),
            provider: "provider".into(),
            model: "selected".into(),
            generation: 0,
        },
    )
    .unwrap()
}

#[test]
fn acp_linux_kilocode_stages_private_chat_config_and_an_empty_read_only_view() {
    let profile = profile();
    let settings = json!({
        "model": "owned/session", "small_model": "owned/session", "subagent_model": "owned/session", "memory_model": "owned/session",
        "enabled_providers": ["owned"],
        "provider": {"owned": {"npm": "@ai-sdk/openai-compatible", "options": {"baseURL": "http://127.0.0.1:1234/v1", "apiKey": "{env:VW_KILO_RELAY_TOKEN}"}, "models": {"session": {"id": "selected"}}}},
    });
    write_bound_config(&profile, settings).unwrap();
    let stage = profile.directory().join("linux");
    let file = stage.join("config/bound.json");
    assert_eq!(file.symlink_metadata().unwrap().mode() & 0o7777, 0o600);
    assert_eq!(stage.symlink_metadata().unwrap().mode() & 0o7777, 0o700);
    assert_eq!(std::fs::read_dir(stage.join("workspace")).unwrap().count(), 0);
    let config: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(config["provider"]["owned"]["options"]["baseURL"], "http://127.0.0.1:1/v1");
    assert_eq!(config["provider"]["owned"]["options"]["apiKey"], profile.binding.bearer_token());
    for alias in ["model", "small_model", "subagent_model", "memory_model"] {
        assert_eq!(config[alias], "owned/session");
    }
    assert_eq!(config["permission"], json!({"*": "deny"}));
    assert_eq!(config["plugin"], json!([]));
    assert_eq!(config["agent"]["title"]["disable"], true);
    let binding = profile.binding.clone();
    let token = binding.bearer_token().to_owned();
    drop(profile);
    assert!(!file.exists());
    assert!(!binding.accepts(&token, binding.identity()));
}

#[test]
fn acp_linux_kilocode_rejects_missing_alias_before_staging() {
    let profile = profile();
    assert!(write_bound_config(&profile, json!({})).is_err());
    assert!(!profile.directory().join("linux").exists());
}
