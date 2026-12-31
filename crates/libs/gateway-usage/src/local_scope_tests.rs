use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use agent_database::GlobalDatabase;
use agent_usage::context;
use app_usage_store::source_settings::{
    advance_statistics_revision, notify_statistics_revision_changed,
};
use axum::http::HeaderMap;
use futures_util::StreamExt;
use rusqlite::TransactionBehavior;

use crate::Host;
use crate::read::ReadQuery;

#[test]
fn usage_read_accepts_filters_without_a_project_or_host() {
    assert!(serde_json::from_str::<ReadQuery>(r#"{"time_zone":"UTC","page":2}"#).is_ok());
    for selector in [r#"{"project_id":"desktop-local"}"#, r#"{"target_host":"desktop-local"}"#] {
        assert!(serde_json::from_str::<ReadQuery>(selector).is_err());
    }
}

#[test]
fn usage_keeps_the_existing_local_ledger_key_for_each_tenant() {
    let tenant = vw_api_transport::TenantScope::new("platform", "company").unwrap();
    let scope = context::local_scope(tenant.clone());
    assert_eq!(scope.tenant_scope(), &tenant);
    assert_eq!(scope.project_id().as_ref(), vw_api_transport::LOCAL_PROJECT_ID);
    assert_eq!(context::local_host().unwrap(), vw_api_transport::LOCAL_HOST_ID);
}

static TEST_DB: OnceLock<Mutex<Option<GlobalDatabase>>> = OnceLock::new();

fn test_db() -> anyhow::Result<GlobalDatabase> {
    TEST_DB
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|guard| guard.clone())
        .ok_or_else(|| anyhow::anyhow!("missing test database"))
}

fn empty_schedules() -> &'static Mutex<
    std::collections::HashMap<
        app_usage::scan_jobs::ScanOwner,
        app_usage::scan_schedule::ScanSchedule,
    >,
> {
    static SCHEDULES: OnceLock<
        Mutex<
            std::collections::HashMap<
                app_usage::scan_jobs::ScanOwner,
                app_usage::scan_schedule::ScanSchedule,
            >,
        >,
    > = OnceLock::new();
    SCHEDULES.get_or_init(Default::default)
}

#[tokio::test]
async fn usage_events_stream_pushes_immediately_on_revision_notification() {
    let slot = TEST_DB.get_or_init(|| Mutex::new(None));

    let temp_dir =
        std::env::temp_dir().join(format!("shiju-gateway-usage-events-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let db_path = temp_dir.join("usage.sqlite3");
    let db = GlobalDatabase::new(&db_path).unwrap();
    context::ensure_usage_store_schema(&db).unwrap();
    *slot.lock().unwrap() = Some(db.clone());

    let host_ctx = Host {
        database: test_db,
        authorize_read: |_, _, _, _| Ok(()),
        authorize_events: |_, _, _, _| Ok("test-principal".into()),
        authorize_maintenance: |_, _, _, _| Err(axum::http::StatusCode::FORBIDDEN),
        authorized_owner: |_, _, _| Err(axum::http::StatusCode::FORBIDDEN),
        apps: || vec!["codex"],
        schedules: empty_schedules,
        discover: |_, _, _, _| Ok(Vec::new()),
    };

    let scope = context::local_scope(vw_api_transport::TenantScope::default());
    let host_id = context::local_host().unwrap();
    let stream = crate::events::revision_event_stream(
        host_ctx,
        scope.clone(),
        host_id.clone(),
        None,
        HeaderMap::new(),
        Duration::from_secs(30),
    )
    .await
    .unwrap();
    let mut stream = std::pin::pin!(stream);

    let first = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("initial event should arrive immediately")
        .expect("stream should yield initial event");
    assert_eq!(first["type"], "usage-revision");
    assert_eq!(first["recover"], true);

    let started = Instant::now();
    db.with_sqlite_transaction(TransactionBehavior::Immediate, |tx| {
        advance_statistics_revision(tx, &scope, &host_id, "codex")
            .map_err(|error| anyhow::anyhow!("{error}"))
    })
    .unwrap();
    notify_statistics_revision_changed();

    let next = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("revision notification should wake stream without waiting for 30s fallback")
        .expect("stream should yield updated revision event");
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(next["recover"], false);
    assert_eq!(next["statistics_revisions"]["codex"], 1);

    *slot.lock().unwrap() = None;
    let _ = std::fs::remove_dir_all(&temp_dir);
}
