// 覆盖配置集合与嵌套字段的密钥加解密及定位错误。

use super::config_secrets::{
    decrypt_config_secrets, decrypt_map_secrets, decrypt_vec_secrets, encrypt_config_secrets,
    encrypt_map_secrets, encrypt_vec_secrets,
};
use super::{Config, TelegramConfig};
use config_agent::DelegateAgentConfig;
use config_routing::EmbeddingRouteConfig;
use secret_store::secrets::SecretStore;
use std::collections::HashMap;
use std::path::PathBuf;

// 集合元素的位置会进入错误上下文，便于定位具体失败字段而不暴露密钥内容。
#[test]
fn vec_and_map_secrets_noop_when_encryption_disabled() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), false);
    let mut vec_values = vec!["alpha".to_string()];
    let mut map_values = HashMap::from([("one".to_string(), "bravo".to_string())]);

    encrypt_vec_secrets(&store, &mut vec_values, "vec").unwrap();
    encrypt_map_secrets(&store, &mut map_values, "map").unwrap();
    decrypt_vec_secrets(&store, &mut vec_values[..], "vec").unwrap();
    decrypt_map_secrets(&store, &mut map_values, "map").unwrap();

    assert_eq!(vec_values, vec!["alpha".to_string()]);
    assert_eq!(map_values.get("one").map(String::as_str), Some("bravo"));
}

#[test]
fn vec_and_map_secrets_encrypt_once_and_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    let mut vec_values = vec!["alpha".to_string(), "bravo".to_string()];
    let mut map_values = HashMap::from([
        ("one".to_string(), "charlie".to_string()),
        ("two".to_string(), "delta".to_string()),
    ]);

    encrypt_vec_secrets(&store, &mut vec_values, "vec").unwrap();
    encrypt_map_secrets(&store, &mut map_values, "map").unwrap();

    assert!(vec_values.iter().all(|value| SecretStore::is_encrypted(value)));
    assert!(map_values.values().all(|value| SecretStore::is_encrypted(value)));
    let encrypted_vec = vec_values.clone();
    let encrypted_map = map_values.clone();

    encrypt_vec_secrets(&store, &mut vec_values, "vec").unwrap();
    encrypt_map_secrets(&store, &mut map_values, "map").unwrap();

    assert_eq!(vec_values, encrypted_vec);
    assert_eq!(map_values, encrypted_map);

    decrypt_vec_secrets(&store, &mut vec_values, "vec").unwrap();
    decrypt_map_secrets(&store, &mut map_values, "map").unwrap();

    assert_eq!(vec_values, vec!["alpha".to_string(), "bravo".to_string()]);
    assert_eq!(map_values.get("one").map(String::as_str), Some("charlie"));
    assert_eq!(map_values.get("two").map(String::as_str), Some("delta"));
}

// 错误路径还要确认原配置或存储保持不变，防止校验失败后留下部分更新。
#[test]
fn vec_and_map_decrypt_errors_include_position() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SecretStore::new(tmp.path(), true);
    let mut vec_values = vec!["plain".to_string(), "enc2:not-hex".to_string()];
    let mut map_values = HashMap::from([("broken".to_string(), "enc2:not-hex".to_string())]);

    let vec_err = decrypt_vec_secrets(&store, &mut vec_values, "vec").unwrap_err().to_string();
    let map_err = decrypt_map_secrets(&store, &mut map_values, "map").unwrap_err().to_string();

    assert!(vec_err.contains("Failed to decrypt vec[1]"));
    assert!(map_err.contains("Failed to decrypt map.broken"));
}

#[test]
fn vec_and_map_encrypt_errors_include_position() {
    let tmp = tempfile::tempdir().unwrap();
    let blocked_path = tmp.path().join("blocked");
    std::fs::write(&blocked_path, "not a directory").unwrap();
    let store = SecretStore::new(&blocked_path, true);
    let mut vec_values = vec!["alpha".to_string()];
    let mut map_values = HashMap::from([("broken".to_string(), "bravo".to_string())]);

    let vec_err = encrypt_vec_secrets(&store, &mut vec_values, "vec").unwrap_err().to_string();
    let map_err = encrypt_map_secrets(&store, &mut map_values, "map").unwrap_err().to_string();

    assert!(vec_err.contains("Failed to encrypt vec[0]"));
    assert!(map_err.contains("Failed to encrypt map.broken"));
}

#[test]
fn config_secrets_encrypt_and_decrypt_representative_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = Config {
        config_path: tmp.path().join("vibewindow.json"),
        api_key: Some("api-key".to_string()),
        ..Config::default()
    };
    config.proxy.http_proxy = Some("http://user:pass@proxy.example:8080".to_string());
    config.proxy.https_proxy = Some("https://user:pass@proxy.example:8443".to_string());
    config.proxy.all_proxy = Some("socks5://user:pass@proxy.example:1080".to_string());
    config.browser.computer_use.api_key = Some("computer-use-key".to_string());
    config.web_search.brave_api_key = Some("brave-key".to_string());
    config.storage.provider.config.db_url = Some("postgres://user:pass@localhost/db".to_string());
    config.gateway.paired_tokens = vec!["paired-token".to_string()];
    config.embedding_routes = vec![EmbeddingRouteConfig {
        hint: "semantic".to_string(),
        provider: "openai".to_string(),
        model: "text-embedding-3-small".to_string(),
        dimensions: Some(1536),
        api_key: Some("embedding-key".to_string()),
    }];
    config.agents.insert(
        "writer".to_string(),
        DelegateAgentConfig {
            provider: "openai".to_string(),
            model: "gpt-4o-mini".to_string(),
            api_key: Some("agent-key".to_string()),
            ..DelegateAgentConfig::default()
        },
    );
    config.channels_config.telegram = Some(TelegramConfig {
        bot_token: "telegram-token".to_string(),
        allowed_users: Vec::new(),
        stream_mode: Default::default(),
        draft_update_interval_ms: 1000,
        interrupt_on_new_message: false,
        mention_only: false,
        group_reply: None,
        base_url: None,
    });

    encrypt_config_secrets(&mut config).unwrap();

    assert!(secret_store::secrets::SecretStore::is_encrypted(
        config.api_key.as_deref().unwrap()
    ));
    assert!(SecretStore::is_encrypted(config.proxy.http_proxy.as_deref().unwrap()));
    assert!(SecretStore::is_encrypted(config.proxy.https_proxy.as_deref().unwrap()));
    assert!(SecretStore::is_encrypted(config.proxy.all_proxy.as_deref().unwrap()));
    assert!(SecretStore::is_encrypted(config.browser.computer_use.api_key.as_deref().unwrap()));
    assert!(SecretStore::is_encrypted(config.web_search.brave_api_key.as_deref().unwrap()));
    assert!(SecretStore::is_encrypted(config.storage.provider.config.db_url.as_deref().unwrap()));
    assert!(SecretStore::is_encrypted(&config.gateway.paired_tokens[0]));
    assert!(SecretStore::is_encrypted(config.embedding_routes[0].api_key.as_deref().unwrap()));
    assert!(SecretStore::is_encrypted(config.agents["writer"].api_key.as_deref().unwrap()));
    assert!(SecretStore::is_encrypted(
        &config.channels_config.telegram.as_ref().unwrap().bot_token
    ));

    decrypt_config_secrets(&mut config, tmp.path()).unwrap();

    assert_eq!(config.api_key.as_deref(), Some("api-key"));
    assert_eq!(config.proxy.http_proxy.as_deref(), Some("http://user:pass@proxy.example:8080"));
    assert_eq!(config.proxy.https_proxy.as_deref(), Some("https://user:pass@proxy.example:8443"));
    assert_eq!(config.proxy.all_proxy.as_deref(), Some("socks5://user:pass@proxy.example:1080"));
    assert_eq!(config.browser.computer_use.api_key.as_deref(), Some("computer-use-key"));
    assert_eq!(config.web_search.brave_api_key.as_deref(), Some("brave-key"));
    assert_eq!(
        config.storage.provider.config.db_url.as_deref(),
        Some("postgres://user:pass@localhost/db")
    );
    assert_eq!(config.gateway.paired_tokens, vec!["paired-token".to_string()]);
    assert_eq!(config.embedding_routes[0].api_key.as_deref(), Some("embedding-key"));
    assert_eq!(config.agents["writer"].api_key.as_deref(), Some("agent-key"));
    assert_eq!(config.channels_config.telegram.as_ref().unwrap().bot_token, "telegram-token");
}

#[test]
fn encrypt_config_secrets_rejects_paths_without_parent_directory() {
    let mut config = Config {
        config_path: PathBuf::new(),
        ..Config::default()
    };

    let err = encrypt_config_secrets(&mut config).unwrap_err().to_string();

    assert!(err.contains("Config path must have a parent directory"));
}

#[test]
fn decrypt_config_secrets_reports_embedding_route_error_context() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = Config {
        embedding_routes: vec![EmbeddingRouteConfig {
            hint: "semantic".to_string(),
            provider: "openai".to_string(),
            model: "text-embedding-3-small".to_string(),
            dimensions: None,
            api_key: Some("enc2:not-hex".to_string()),
        }],
        ..Config::default()
    };

    let error = decrypt_config_secrets(&mut config, tmp.path())
        .expect_err("invalid embedding route secret");

    assert!(error.to_string().contains("config.embedding_routes.*.api_key"));
}

#[test]
fn encrypt_config_secrets_reports_embedding_route_storage_error() {
    let tmp = tempfile::tempdir().unwrap();
    let blocked_path = tmp.path().join("blocked");
    std::fs::write(&blocked_path, "not a directory").unwrap();
    let mut config = Config {
        config_path: blocked_path.join("vibewindow.json"),
        embedding_routes: vec![EmbeddingRouteConfig {
            hint: "semantic".to_string(),
            provider: "openai".to_string(),
            model: "text-embedding-3-small".to_string(),
            dimensions: None,
            api_key: Some("embedding-key".to_string()),
        }],
        ..Config::default()
    };

    let error =
        encrypt_config_secrets(&mut config).expect_err("unwritable embedding route secret store");

    assert!(error.to_string().contains("config.embedding_routes.*.api_key"));
}

#[test]
fn config_secrets_channel_failure_does_not_block_core_configuration() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = Config {
        channels_config: serde_json::from_value(serde_json::json!({
            "cli": true,
            "dingtalk": {"client_id":"fixture", "client_secret":"enc2:not-hex"}
        }))
        .unwrap(),
        ..Config::default()
    };
    decrypt_config_secrets(&mut config, tmp.path()).unwrap();
    assert!(config.channels_config.unavailable_channels.contains("dingtalk:default"));
    config.api_key = Some("enc2:not-hex".into());
    assert!(decrypt_config_secrets(&mut config, tmp.path()).is_err());
}

#[test]
fn unreadable_memory_database_url_can_be_replaced_without_blocking_config_load() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = Config {
        config_path: tmp.path().join("config.json"),
        ..Config::default()
    };
    let unreadable = "enc2:not-hex";
    config.memory.backend = "postgres".into();
    config.storage.provider.config.db_url = Some(unreadable.into());

    decrypt_config_secrets(&mut config, tmp.path()).unwrap();
    encrypt_config_secrets(&mut config).unwrap();
    assert_eq!(config.storage.provider.config.db_url.as_deref(), Some(unreadable));

    let replacement = "postgres://localhost/memory";
    config.storage.provider.config.db_url = Some(replacement.into());
    encrypt_config_secrets(&mut config).unwrap();
    decrypt_config_secrets(&mut config, tmp.path()).unwrap();
    assert_eq!(config.storage.provider.config.db_url.as_deref(), Some(replacement));
}
