//! 验证持久化设置变化、项目覆盖、租户隔离与解密失败后的恢复。
use crate::runtime_schema::{Config, apply_env_overrides, validate_config};
use crate::runtime_schema::config_save::save_config_to_store;
use crate::schema::config_io::merge_config_payload;
use crate::store::SystemConfigStore;
use agent_database::GlobalDatabase;
use vw_api_transport::id::TenantScope;

type DomainWatcher = crate::schema::channel_reload::ChannelConfigWatcher<SystemConfigStore>;
struct ChannelConfigWatcher {
    inner: DomainWatcher,
    store: SystemConfigStore,
}
impl ChannelConfigWatcher {
    fn from_store(store: SystemConfigStore, config: &Config, include_project: bool) -> anyhow::Result<Self> {
        let inner = DomainWatcher::from_store(store.clone(), config, include_project,
            TenantScope::default(), apply_env_overrides, validate_config, merge_config_payload)?;
        Ok(Self { inner, store })
    }
    async fn poll(&mut self, current: &Config) -> anyhow::Result<Option<crate::schema::ChannelsConfig>> {
        self.inner.poll(current).await
    }
}
use tempfile::TempDir;

fn fixture() -> (TempDir, Config, ChannelConfigWatcher) {
    let temp = TempDir::new().unwrap();
    let store =
        SystemConfigStore::new(GlobalDatabase::new(temp.path().join("config.sqlite3")).unwrap())
            .unwrap();
    let config = Config {
        config_path: temp.path().join("vibewindow.json"),
        workspace_dir: temp.path().to_path_buf(),
        ..Config::default()
    };
    let source = ChannelConfigWatcher::from_store(store, &config, false).unwrap();
    (temp, config, source)
}

fn set_qq(config: &mut Config, token: &str) {
    config.channels_config.qq = Some(
        serde_json::from_value(serde_json::json!({
            "app_id": "fixture", "app_secret": token, "allowed_users": ["alice"]
        }))
        .unwrap(),
    );
}

fn save(source: &ChannelConfigWatcher, config: &Config) {
    save_config_to_store(config, &TenantScope::default(), &source.store).unwrap();
}

#[tokio::test]
async fn channel_reload_detects_add_edit_and_disable_without_unrelated_reconnects() {
    let (_temp, mut config, mut source) = fixture();
    save(&source, &config);
    assert!(source.poll(&config).await.unwrap().is_none());
    let mut saved = config.clone();
    set_qq(&mut saved, "first-token");
    saved.channels_config.wecom_instances.push(config_channel_services::WeComInstanceConfig {
        id: crate::schema::WeComConfig::CRON_INSTANCE.into(),
        config: crate::schema::WeComConfig { bot_id: "test-bot".into(), secret: "test-secret".into() },
    });
    save(&source, &saved);
    config.channels_config = source.poll(&config).await.unwrap().unwrap();
    assert_eq!(config.channels_config.qq.as_ref().unwrap().app_secret, "first-token");
    assert!(source.poll(&config).await.unwrap().is_none());

    set_qq(&mut saved, "second-token");
    saved.channels_config.qq.as_mut().unwrap().allowed_users = vec!["bob".into()];
    save(&source, &saved);
    config.channels_config = source.poll(&config).await.unwrap().unwrap();
    let qq = config.channels_config.qq.as_ref().unwrap();
    assert_eq!(qq.app_secret, "second-token");
    assert_eq!(qq.allowed_users, ["bob"]);
    saved.default_temperature = 0.2;
    save(&source, &saved); // 加密密文可以变化，但有效通道配置未变。
    assert!(source.poll(&config).await.unwrap().is_none());

    saved.channels_config.wecom_cron_display_names.insert(
        crate::schema::WeComConfig::CRON_INSTANCE.into(),
        "值班通知".into(),
    );
    save(&source, &saved);
    assert!(source.poll(&config).await.unwrap().is_none());

    saved.channels_config.qq = None;
    save(&source, &saved);
    assert!(source.poll(&config).await.unwrap().unwrap().qq.is_none());
}

#[tokio::test]
async fn channel_reload_ignores_other_tenants_and_respects_project_overrides() {
    let (_temp, config, mut source) = fixture();
    save(&source, &config);
    let mut saved = config.clone();
    set_qq(&mut saved, "other-tenant-token");
    save_config_to_store(&saved, &TenantScope::new("other", "company").unwrap(), &source.store)
        .unwrap();
    assert!(source.poll(&config).await.unwrap().is_none());
    set_qq(&mut saved, "global-token");
    save(&source, &saved);
    let store = source.store.clone();
    source = ChannelConfigWatcher::from_store(store, &config, true).unwrap();
    let project = config.workspace_dir.to_str().unwrap();
    source.store.upsert_project(&TenantScope::default(), project,
        r#"{"channels_config":{"qq":{"app_id":"fixture","app_secret":"project-token","allowed_users":["project-user"]}}}"#).unwrap();
    let channels = source.poll(&config).await.unwrap().unwrap();
    assert_eq!(channels.qq.unwrap().app_secret, "project-token");
}

#[tokio::test]
async fn channel_reload_isolates_invalid_secrets_and_recovers_on_next_save() {
    let (_temp, config, mut source) = fixture();
    save(&source, &config);
    assert!(source.poll(&config).await.unwrap().is_none());
    source
        .store
        .upsert(&TenantScope::default(), r#"{"channels_config":{"cli":true,"qq":{"app_id":"fixture","app_secret":"enc2:not-hex","allowed_users":["alice"]}}}"#)
        .unwrap();
    let isolated = source.poll(&config).await.unwrap().unwrap();
    assert!(isolated.unavailable_channels.contains("qq:default"));
    assert!(isolated.available_channels().qq.is_none());
    assert_eq!(isolated.qq.unwrap().app_secret, "enc2:not-hex");
    assert!(source.poll(&config).await.unwrap().is_none());
    assert!(config.channels_config.qq.is_none());
    let mut saved = config.clone();
    set_qq(&mut saved, "recovered-token");
    save(&source, &saved);
    assert_eq!(
        source.poll(&config).await.unwrap().unwrap().qq.unwrap().app_secret,
        "recovered-token"
    );
}
