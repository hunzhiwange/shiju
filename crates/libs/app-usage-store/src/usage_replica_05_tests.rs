use super::*;
use crate::store::*;
use vw_api_transport::id::{ProjectId, ProjectScope};
fn scope() -> ProjectScope {
    ProjectScope::for_default_tenant(ProjectId("replica-fixture".into())).unwrap()
}

fn insert(db: &mut Connection, id: &str, time: i64, first: f64, app: &str, kind: UsageSourceKind) {
    let record: UsageRecord = serde_json::from_value(serde_json::json!({
        "id":id,"started_at_unix_seconds":time,"provider":{"kind":"unknown"},
        "sources":[{"source_id":id,"kind":kind,"app":app,
            "native_request_id":id,"native_session_id":"fixture"}],
        "models":{"request_model":"fixture","response_model":null,"pricing_model":null},
        "status":"succeeded","billable":true,"tokens":null,
        "cost":{"source":"unknown","amount_usd":null},
        "performance":{"first_token_ms":{"value":first,"kind":"measured"},
            "latency_ms":{"value":first+1000.0,"kind":"measured"},
            "output_tokens_per_second":null},"suspected_duplicate_of":null
    }))
    .unwrap();
    save_usage_record(
        db,
        &scope(),
        &UsageSourceIdentity {
            target_host: "host".into(),
            app: app.into(),
            instance_id: "fixture".into(),
            kind,
            file_identity: "fixture".into(),
            native_session_id: Some("fixture".into()),
            native_request_id: id.into(),
        },
        &StoredUsageRecord { record, status_code: Some(200), failure: None },
    )
    .unwrap();
}

#[test]
fn usage_replica_05_provider_application_identity_survives_rollup() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize_usage_store(&mut db).unwrap();
    insert(&mut db, "one", 1, 100.0, "codex", UsageSourceKind::Native);
    insert(&mut db, "two", 2, 200.0, "claude", UsageSourceKind::Relay);
    let range = UsageResolvedRange {
        start_unix_seconds: None,
        end_unix_seconds: UsageUnixSeconds(50 * 86400),
        time_zone: "UTC".into(),
    };
    let read = |db: &Connection| {
        get_provider_stats(db, &scope(), "host", &range, &UsageFilter::default()).unwrap()
    };
    let rows = read(&db);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.stats.counts.total_requests == 1));
    assert_ne!(rows[0].app, rows[1].app);
    assert!(rows.iter().all(|r| r.session_logs_only == (r.app.as_deref() == Some("codex"))));
    crate::retention::rollup_and_prune(&mut db, &scope(), "host", 40 * 86400, || false).unwrap();
    let rows = read(&db);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.stats.counts.total_requests == 1));
    assert!(rows.iter().all(|r| r.session_logs_only == (r.app.as_deref() == Some("codex"))));

    insert(&mut db, "three", 41 * 86400, 300.0, "codex", UsageSourceKind::Relay);
    let rows = read(&db);
    let codex = rows.iter().find(|r| r.app.as_deref() == Some("codex")).unwrap();
    assert_eq!(codex.stats.counts.total_requests, 2);
    assert!(!codex.session_logs_only);
}

fn insert_priced(
    db: &mut Connection,
    id: &str,
    time: i64,
    app: &str,
    cost_source: UsageCostSource,
    cost_usd: Option<&str>,
    pricing_model: Option<&str>,
) {
    let record = UsageRecord {
        id: id.into(),
        started_at_unix_seconds: UsageUnixSeconds(time),
        provider: UsageProvider::Known { provider_id: "openai".into() },
        sources: vec![UsageSourceRef {
            source_id: id.into(),
            kind: UsageSourceKind::Native,
            app: app.into(),
            native_request_id: Some(id.into()),
            native_session_id: Some("session-1".into()),
        }],
        models: UsageModels {
            request_model: Some("gpt-test".into()),
            response_model: Some("gpt-test".into()),
            pricing_model: pricing_model.map(str::to_owned),
            pricing_multiplier: pricing_model.map(|_| "1".into()),
            multiplier_basis: None,
        },
        status: UsageRequestStatus::Succeeded,
        billable: true,
        tokens: Some(UsageTokens {
            input: Some(10),
            output: Some(5),
            reasoning: None,
            cache_read: None,
            cache_creation: None,
            cache_creation_1h: None,
            input_semantics: UsageInputSemantics::Fresh,
            reasoning_semantics: UsageReasoningSemantics::IncludedInOutput,
        }),
        cost: UsageCost { source: cost_source, amount_usd: cost_usd.map(str::to_owned) },
        performance: UsagePerformance {
            first_token_ms: None,
            latency_ms: None,
            output_tokens_per_second: None,
        },
        suspected_duplicate_of: None,
    };
    save_usage_record(
        db,
        &scope(),
        &UsageSourceIdentity {
            target_host: "host".into(),
            app: app.into(),
            instance_id: "fixture".into(),
            kind: UsageSourceKind::Native,
            file_identity: "fixture".into(),
            native_session_id: Some("session-1".into()),
            native_request_id: id.into(),
        },
        &StoredUsageRecord { record, status_code: Some(200), failure: None },
    )
    .unwrap();
}

#[test]
fn rollup_merges_same_day_different_seconds_into_single_row_and_migrates_legacy_rows() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize_usage_store(&mut db).unwrap();
    insert_priced(
        &mut db,
        "r1",
        10,
        "codex",
        UsageCostSource::Calculated,
        Some("0.1"),
        Some("gpt-test"),
    );
    insert_priced(
        &mut db,
        "r2",
        500,
        "codex",
        UsageCostSource::Calculated,
        Some("0.2"),
        Some("gpt-test"),
    );
    insert_priced(
        &mut db,
        "r3",
        86_399,
        "codex",
        UsageCostSource::Calculated,
        Some("0.3"),
        Some("gpt-test"),
    );

    let archived =
        crate::retention::rollup_and_prune(&mut db, &scope(), "host", 40 * 86400, || false)
            .unwrap();
    assert_eq!(archived, 3);

    let rollup_rows: i64 =
        db.query_row("SELECT COUNT(*) FROM usage_daily_rollups", [], |row| row.get(0)).unwrap();
    assert_eq!(rollup_rows, 1);

    let rollups = crate::retention::load_daily_rollups(&db, &scope(), "host").unwrap();
    assert_eq!(rollups.len(), 1);
    assert_eq!(rollups[0].dimensions.day_unix_seconds, 0);
    assert_eq!(rollups[0].dimensions.started_at_unix_seconds, None);
    assert_eq!(rollups[0].request_count, 3);
    assert_eq!(rollups[0].known_cost_usd, "0.6");
    let tokens = rollups[0].tokens.as_ref().unwrap();
    assert_eq!((tokens.input, tokens.output), (Some(30), Some(15)));

    let range = UsageResolvedRange {
        start_unix_seconds: None,
        end_unix_seconds: UsageUnixSeconds(50 * 86400),
        time_zone: "UTC".into(),
    };
    let summary =
        crate::summary::get_usage_summary(&db, &scope(), "host", &range, &UsageFilter::default())
            .unwrap();
    assert_eq!(summary.counts.total_requests, 3);
    assert_eq!(summary.known_cost_usd, "0.6");
    let providers =
        get_provider_stats(&db, &scope(), "host", &range, &UsageFilter::default()).unwrap();
    assert_eq!(providers.len(), 1);
    assert_eq!(providers[0].stats.counts.total_requests, 3);
    assert_eq!(providers[0].stats.costs[0].amount_usd, "0.6");

    // Seed two legacy inflated daily rollup rows containing second-level started_at_unix_seconds.
    let scope_key = serde_json::to_string(&(&scope(), "host")).unwrap();
    for second in [86_410_i64, 86_420_i64] {
        let mut legacy = rollups[0].clone();
        legacy.dimensions.day_unix_seconds = 86_400;
        legacy.dimensions.started_at_unix_seconds = Some(second);
        legacy.request_count = 1;
        legacy.known_cost_usd = "0.25".into();
        if let Some(t) = &mut legacy.tokens {
            t.input = Some(10);
            t.output = Some(5);
        }
        let dim_key = serde_json::to_string(&legacy.dimensions).unwrap();
        let payload = serde_json::to_string(&legacy).unwrap();
        db.execute(
            "INSERT INTO usage_daily_rollups(scope_key, dimensions_key, payload_json, day_unix_seconds)
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![scope_key, dim_key, payload, 86_400_i64],
        )
        .unwrap();
    }

    let pruned =
        crate::retention::rollup_and_prune(&mut db, &scope(), "host", 40 * 86400, || false)
            .unwrap();
    assert_eq!(pruned, 0);
    let migrated = crate::retention::load_daily_rollups(&db, &scope(), "host").unwrap();
    assert_eq!(migrated.len(), 2);
    let day1 = migrated.iter().find(|r| r.dimensions.day_unix_seconds == 86_400).unwrap();
    assert_eq!(day1.dimensions.started_at_unix_seconds, None);
    assert_eq!(day1.request_count, 2);
    assert_eq!(day1.known_cost_usd, "0.5");
}

#[test]
fn sql_pushdown_skips_out_of_window_records_and_backfills_only_unknown_cost() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize_usage_store(&mut db).unwrap();
    insert_priced(
        &mut db,
        "in-window",
        200,
        "codex",
        UsageCostSource::Unknown,
        None,
        Some("gpt-test"),
    );
    insert_priced(
        &mut db,
        "already-priced",
        210,
        "codex",
        UsageCostSource::Calculated,
        Some("0.5"),
        Some("gpt-test"),
    );

    // Insert an out-of-window row with invalid JSON; SQL range pushdown must skip it without deserializing.
    let scope_key = serde_json::to_string(&(&scope(), "host")).unwrap();
    db.execute(
        "INSERT INTO usage_records(scope_key, record_id, payload_json, error_message, started_at, provider_id, app, model, status, billable, cost_source)
         VALUES (?1, 'corrupt-outside', 'not-valid-json', NULL, 50, 'openai', 'codex', 'gpt-test', 'succeeded', 1, 'calculated')",
        [&scope_key],
    )
    .unwrap();

    let range = UsageResolvedRange {
        start_unix_seconds: Some(UsageUnixSeconds(100)),
        end_unix_seconds: UsageUnixSeconds(300),
        time_zone: "UTC".into(),
    };
    let summary =
        crate::summary::get_usage_summary(&db, &scope(), "host", &range, &UsageFilter::default())
            .unwrap();
    assert_eq!(summary.counts.total_requests, 2);
    let models = get_model_stats(&db, &scope(), "host", &range, &UsageFilter::default()).unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].stats.counts.total_requests, 2);

    // Verify backfill_unknown_costs scans only cost_source = 'unknown' rows.
    let progress =
        crate::pricing_batch::backfill_unknown_costs(&mut db, &scope(), "host", 16, || false)
            .unwrap();
    assert_eq!(progress.scanned, 1);
    assert_eq!(progress.changed, 0);
}

#[test]
fn scan_usage_file_fast_skips_unchanged_file_with_zero_writes() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize_usage_store(&mut db).unwrap();
    let path = std::env::temp_dir()
        .join(format!("shiju-usage-cursor-fast-skip-{}.jsonl", std::process::id()));
    std::fs::write(&path, "{\"line\":1}\n").unwrap();

    let key = crate::cursors::UsageCursorKey {
        target_host: "host".into(),
        app: "claude".into(),
        instance_id: "inst".into(),
        file_identity: "file-1".into(),
    };
    let mut file = std::fs::File::open(&path).unwrap();
    let first =
        crate::cursors::scan_usage_file(&mut db, &scope(), &key, &mut file, |_, _| Ok(Vec::new()))
            .unwrap();
    assert_eq!(first.records, 0);
    assert!(first.cursor.file_size.is_some());
    assert!(first.cursor.modified_nanos.is_some());

    let changes_before = db.total_changes();
    let second = crate::cursors::scan_usage_file(&mut db, &scope(), &key, &mut file, |_, _| {
        panic!("unchanged file must fast-skip without parsing")
    })
    .unwrap();
    assert_eq!(second.records, 0);
    assert!(!second.history_changed);
    assert_eq!(db.total_changes(), changes_before);

    let _ = std::fs::remove_file(&path);
}
