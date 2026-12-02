use super::{
    live::{commit::*, write_guard::lock_app},
    mode_state::*,
};
use serde_json::json;
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
};
use {vw_api_app_identity::AppId, vw_api_transport::id::TenantScope};
fn tenant() -> TenantScope {
    TenantScope::new("p", "c").unwrap()
}
fn configuration() -> ClientConfiguration {
    ClientConfiguration::saved(AppId::Claude,&json!({"env":{"ANTHROPIC_BASE_URL":"https://fixture.example","ANTHROPIC_API_KEY":"fake-private-secret","ANTHROPIC_MODEL":"fixture","CLAUDE_CODE_DISABLE_ARTIFACT":"1"}}), false).unwrap()
}
#[test]
fn cc04_mode_state_contract_is_canonical_and_application_scoped() {
    let a = ClientConfiguration::ClaudeDesktop {
        profile: json!({"nested":{"a":1,"b":2},"models":["one","two"]}),
    };
    let b = ClientConfiguration::ClaudeDesktop {
        profile: serde_json::from_str(r#"{"models":["one","two"],"nested":{"b":2,"a":1}}"#)
            .unwrap(),
    };
    assert!(a.contract() == b.contract());
    let c = ClientConfiguration::Grok {
        document: json!({"nested":{"a":1,"b":2},"models":["one","two"]}),
    };
    assert!(a.contract() != c.contract());
    let d = ClientConfiguration::ClaudeDesktop {
        profile: json!({"nested":{"a":1,"b":2},"models":["two","one"]}),
    };
    assert!(a.contract() != d.contract());
    assert!(ClientConfiguration::saved(AppId::Pi, &json!({}), false).is_err());
    assert!(ClientConfiguration::saved(AppId::Claude, &json!({"env":[]}), false).is_err());
}
#[test]
fn cc04_mode_state_read_only_does_not_provision_or_touch_native_file() {
    let root = tempfile::tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let path = root.path().join("native");
    fs::write(&path, b"unchanged").unwrap();
    let before = fs::metadata(&path).unwrap();
    assert!(
        ProviderTransactions::open_existing(root.path(), ExecutionHostId::new("host").unwrap())
            .unwrap()
            .is_none()
    );
    assert!(!root.path().join("provider-live").exists());
    let state = AppState::default();
    let _ = observe(&state, &tenant()).unwrap();
    let after = fs::metadata(&path).unwrap();
    assert_eq!(
        (before.ino(), before.mtime(), before.mtime_nsec()),
        (after.ino(), after.mtime(), after.mtime_nsec())
    );
    assert_eq!(fs::read(path).unwrap(), b"unchanged");
}
#[test]
fn cc04_mode_state_legacy_state_and_all_client_contracts_are_explicit() {
    let configs = [
        ClientConfiguration::Gemini {
            env: Default::default(),
            config: json!({"model":{"name":"fixture"}}),
        },
        ClientConfiguration::Grok { document: json!({"models":{"default":"fixture"}}) },
        ClientConfiguration::Codex {
            config: json!({"model":"fixture"}),
            auth: json!({"OPENAI_API_KEY":"fake-placeholder"}),
        },
        ClientConfiguration::ClaudeDesktop {
            profile: json!({"inferenceModels":[{"id":"fixture","name":"Display"}]}),
        },
    ];
    for config in configs {
        let contract = config.contract();
        assert_eq!(contract.version, 2);
        assert!(contract != configuration().contract());
    }
    let gemini =
        ClientConfiguration::saved(AppId::Gemini, &json!({"env":{},"config":{}}), true).unwrap();
    let custom =
        ClientConfiguration::saved(AppId::Gemini, &json!({"env":{},"config":{}}), false).unwrap();
    assert!(gemini.contract() != custom.contract());
    let grok = ClientConfiguration::saved(AppId::GrokBuild, &json!({"config":""}), true).unwrap();
    assert_eq!(grok.contract().version, 2);
}

#[test]
fn cc04_mode_state_contract_filters_exclusive_fields() {
    let c = ClientConfiguration::Codex {
        config: json!({"model_context_window":128000,"model":"fixture"}),
        auth: json!({}),
    }
    .contract();
    assert_eq!(c.exclusive.get("model_context_window"), Some(&json!(128000)));
    assert!(!c.exclusive.contains_key("model"));
}
