use app_usage_store::cache::UsageCacheKey;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};
use vw_api_transport::ProjectScope;

#[derive(Clone)]
pub struct CacheChange {
    pub scope: ProjectScope,
    pub principal: String,
    pub host: String,
    pub app: String,
    pub provider: String,
    pub revision: String,
}

pub fn cache_channel() -> &'static tokio::sync::broadcast::Sender<CacheChange> {
    static CHANNEL: OnceLock<tokio::sync::broadcast::Sender<CacheChange>> = OnceLock::new();
    CHANNEL.get_or_init(|| tokio::sync::broadcast::channel(256).0)
}

pub fn revision_channel() -> &'static tokio::sync::watch::Sender<u64> {
    static CHANNEL: OnceLock<tokio::sync::watch::Sender<u64>> = OnceLock::new();
    CHANNEL.get_or_init(|| {
        let (sender, _receiver) = tokio::sync::watch::channel(0u64);
        let notify_sender = sender.clone();
        app_usage_store::source_settings::register_statistics_revision_listener(Arc::new(
            move || {
                notify_sender.send_modify(|seq| *seq = seq.wrapping_add(1));
            },
        ));
        sender
    })
}

pub fn notify_revisions_changed() {
    revision_channel().send_modify(|seq| *seq = seq.wrapping_add(1));
}

pub fn cache_updated(key: &UsageCacheKey, revision: uuid::Uuid) {
    let Ok(serde_json::Value::String(app)) = serde_json::to_value(key.app) else {
        tracing::warn!("usage cache event has invalid application identity");
        return;
    };
    let _ = cache_channel().send(CacheChange {
        scope: key.project.clone(),
        principal: key.principal.clone(),
        host: key.host.clone(),
        app,
        provider: key.provider.clone(),
        revision: revision.to_string(),
    });
}

pub fn revisions(
    database: &agent_database::GlobalDatabase,
    scope: &ProjectScope,
    host: &str,
) -> anyhow::Result<BTreeMap<String, u64>> {
    crate::context::ensure_usage_store_schema(database)?;
    database.with_sqlite_connection(|connection| {
        app_usage_store::source_settings::load_scope_revisions(connection, scope, host)
            .map_err(|error| anyhow::anyhow!("load usage statistics revisions: {error}"))
    })
}
