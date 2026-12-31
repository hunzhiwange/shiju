use app_usage::logs::*;
use app_usage_store::store::*;
use rusqlite::Connection;
use {vw_api_transport::id::ProjectId, vw_api_transport::id::ProjectScope, vw_api_usage::*};

fn scope(project: &str) -> ProjectScope {
    ProjectScope::for_default_tenant(ProjectId(project.into())).unwrap()
}
fn insert(db: &mut Connection, project: &str, host: &str, id: &str, time: i64, code: u16) {
    let record: UsageRecord = serde_json::from_value(serde_json::json!({
        "id": id, "started_at_unix_seconds": time, "provider": {"kind":"unknown"},
        "sources": [{"source_id":"native-source", "kind":"native", "app":"codex",
            "native_request_id":id, "native_session_id":"session"}],
        "models":{"request_model":"request", "response_model":"response", "pricing_model":"price",
            "pricing_multiplier":null, "multiplier_basis":null},
        "status":"failed", "billable":false, "tokens":null,
        "cost":{"source":"unknown", "amount_usd":null},
        "performance":{"first_token_ms":null, "latency_ms":null,
            "output_tokens_per_second":{"value":12.0,"kind":"estimated"}},
        "suspected_duplicate_of":null
    }))
    .unwrap();
    save_usage_record(
        db,
        &scope(project),
        &UsageSourceIdentity {
            target_host: host.into(),
            app: "codex".into(),
            instance_id: "instance".into(),
            kind: UsageSourceKind::Native,
            file_identity: "private-file".into(),
            native_session_id: Some("session".into()),
            native_request_id: id.into(),
        },
        &StoredUsageRecord {
            record,
            status_code: Some(code),
            failure: Some(UsageFailure::Upstream),
        },
    )
    .unwrap();
}
fn query() -> UsageQuery {
    UsageQuery {
        range: UsageRange::Absolute {
            start_unix_seconds: UsageUnixSeconds(10),
            end_unix_seconds: UsageUnixSeconds(20),
        },
        filter: UsageFilter {
            app: Some("codex".into()),
            source_kind: Some(UsageSourceKind::Native),
            provider: Some(UsageProvider::Unknown),
            request_model: Some("request".into()),
            response_model: Some("response".into()),
            pricing_model: Some("price".into()),
            native_session_id: Some("session".into()),
            status: Some(UsageRequestStatus::Failed),
            status_code: None,
            billable: Some(false),
        },
        cursor: None,
        limit: Some(1),
    }
}
#[test]
fn usage17_logs_combined_filters_keep_total_and_detail_consistent() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize_usage_store(&mut db).unwrap();
    for (id, time, code) in [("a", 10, 429), ("b", 10, 500), ("before", 9, 408), ("end", 20, 504)] {
        insert(&mut db, "p", "host", id, time, code);
    }
    insert(&mut db, "other", "host", "foreign-project", 10, 401);
    insert(&mut db, "p", "other", "foreign-host", 10, 403);
    let mut q = query();
    let first =
        query_usage_logs(&db, &scope("p"), "host", &q, "UTC", UsageUnixSeconds(30)).unwrap();
    assert_eq!(first.counts.total_requests, 2);
    assert_eq!(first.counts.billable_requests, 0);
    assert_eq!(first.counts.unknown_cost_requests, 2);
    assert_eq!(first.sources.len(), 1);
    assert_eq!(first.sources[0].counts.total_requests, 2);
    assert_eq!(first.page.items[0].record.id, "b");
    assert_eq!(first.status_codes, vec![429, 500]);
    q.cursor = first.page.next_cursor;
    let second =
        query_usage_logs(&db, &scope("p"), "host", &q, "UTC", UsageUnixSeconds(40)).unwrap();
    assert_eq!(second.page.items[0].record.id, "a");
    assert!(second.page.next_cursor.is_none());
    let detail = get_usage_log_detail(&db, &scope("p"), "host", "a").unwrap().unwrap();
    assert_eq!(detail.record, second.page.items[0].record);
    assert_eq!(detail.record.provider, UsageProvider::Unknown);
    assert_eq!(
        detail.record.performance.output_tokens_per_second.unwrap().kind,
        UsageMeasurementKind::Estimated
    );
    assert_eq!(detail.error_message.as_deref(), Some("Upstream request failed"));
    assert!(get_usage_log_detail(&db, &scope("other"), "host", "a").unwrap().is_none());
    assert!(!serde_json::to_string(&second).unwrap().contains("private-file"));
    let mut status_q = query();
    status_q.filter.status_code = Some(429);
    let filtered =
        query_usage_logs(&db, &scope("p"), "host", &status_q, "UTC", UsageUnixSeconds(30)).unwrap();
    assert_eq!(filtered.counts.total_requests, 1);
    assert_eq!(filtered.page.items[0].record.id, "a");
    assert_eq!(filtered.status_codes, vec![429, 500]);
    q.filter.provider = Some(UsageProvider::Known { provider_id: "x".into() });
    assert_eq!(
        query_usage_logs(&db, &scope("p"), "host", &q, "UTC", UsageUnixSeconds(30)).unwrap_err(),
        UsageLogsError::InvalidInput
    );
}
#[test]
fn usage17_logs_rejects_invalid_limits_and_changed_snapshots() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize_usage_store(&mut db).unwrap();
    insert(&mut db, "p", "host", "a", 10, 500);
    insert(&mut db, "p", "host", "b", 11, 500);
    let mut q = query();
    q.range = UsageRange::All;
    let first =
        query_usage_logs(&db, &scope("p"), "host", &q, "UTC", UsageUnixSeconds(30)).unwrap();
    q.cursor = first.page.next_cursor;
    assert!(query_usage_logs(&db, &scope("p"), "host", &q, "UTC", UsageUnixSeconds(40)).is_ok());
    insert(&mut db, "p", "host", "c", 12, 500);
    assert_eq!(
        query_usage_logs(&db, &scope("p"), "host", &q, "UTC", UsageUnixSeconds(40)).unwrap_err(),
        UsageLogsError::RevisionConflict
    );
    q.cursor = None;
    for limit in [0, MAX_USAGE_LOG_PAGE_SIZE + 1] {
        q.limit = Some(limit);
        assert_eq!(
            query_usage_logs(&db, &scope("p"), "host", &q, "UTC", UsageUnixSeconds(30))
                .unwrap_err(),
            UsageLogsError::InvalidInput
        );
    }
}

#[test]
fn numbered_pages_use_the_filtered_order_and_clamp_to_the_last_page() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize_usage_store(&mut db).unwrap();
    for (id, time, code) in [("a", 11, 500), ("b", 12, 500), ("ignored", 13, 429), ("c", 12, 500)] {
        insert(&mut db, "p", "host", id, time, code);
    }
    let mut q = query();
    q.filter.status_code = Some(500);
    let read = |query: &UsageQuery, page| {
        query_usage_log_page(&db, &scope("p"), "host", query, "UTC", UsageUnixSeconds(30), page)
    };

    let first = read(&q, 1).unwrap();
    assert_eq!(first.page.items[0].record.id, "c");
    let second = read(&q, 2).unwrap();
    assert_eq!(second.counts.total_requests, 3);
    assert_eq!(second.page.items[0].record.id, "b");
    let last = read(&q, u64::MAX).unwrap();
    assert_eq!(last.page.items[0].record.id, "a");
    assert!(last.page.next_cursor.is_none());
    assert_eq!(read(&q, 0).unwrap_err(), UsageLogsError::InvalidInput);

    q.cursor = first.page.next_cursor;
    assert_eq!(read(&q, 2).unwrap_err(), UsageLogsError::InvalidInput);
}

#[test]
fn logs_keep_full_counts_and_detect_changes_before_the_cursor() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize_usage_store(&mut db).unwrap();
    for id in ["a", "b", "c", "d", "e"] {
        insert(&mut db, "p", "host", id, 10, 500);
    }
    let mut q = query();
    q.limit = Some(2);
    let now = UsageUnixSeconds(30);
    let second = query_usage_log_page(&db, &scope("p"), "host", &q, "UTC", now, 2).unwrap();
    assert_eq!(second.page.items[0].record.id, "c");
    assert_eq!(second.page.items[1].record.id, "b");
    let last = query_usage_log_page(&db, &scope("p"), "host", &q, "UTC", now, u64::MAX).unwrap();
    assert_eq!(last.page.items.len(), 1);
    assert_eq!(last.page.items[0].record.id, "a");
    assert!(last.page.next_cursor.is_none());

    q.cursor = Some(second.page.next_cursor.unwrap());
    let tail = query_usage_logs(&db, &scope("p"), "host", &q, "UTC", now).unwrap();
    assert_eq!(tail.page.items[0].record.id, "a");
    assert_eq!(tail.counts.total_requests, 5);
    assert_eq!(tail.sources[0].counts.total_requests, 5);

    // Change an earlier row without advancing the revision.
    db.execute(
        "UPDATE usage_records SET payload_json=json_set(payload_json, '$.status_code', 429)
         WHERE record_id='e'",
        [],
    )
    .unwrap();
    assert_eq!(
        query_usage_logs(&db, &scope("p"), "host", &q, "UTC", now).unwrap_err(),
        UsageLogsError::RevisionConflict,
    );
}

#[test]
fn keyset_pagination_skips_out_of_window_rows_and_matches_sources_query() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize_usage_store(&mut db).unwrap();
    for (id, time, code) in
        [("r1", 10, 500), ("r2", 11, 500), ("r3", 12, 500), ("r4", 13, 500), ("r5", 14, 500)]
    {
        insert(&mut db, "p", "host", id, time, code);
    }
    // Insert an out-of-window row with invalid JSON to verify SQL range pushdown skips it.
    let scope_key = serde_json::to_string(&(&scope("p"), "host")).unwrap();
    db.execute(
        "INSERT INTO usage_records(scope_key, record_id, payload_json, error_message, started_at, provider_id, app, model, status, billable, cost_source)
         VALUES (?1, 'corrupt-outside', 'not-json', NULL, 99, NULL, 'codex', 'price', 'failed', 0, 'unknown')",
        [&scope_key],
    )
    .unwrap();

    let mut q = query();
    q.limit = Some(2);
    let now = UsageUnixSeconds(30);
    let page1 = query_usage_logs(&db, &scope("p"), "host", &q, "UTC", now).unwrap();
    assert_eq!(page1.counts.total_requests, 5);
    assert_eq!(
        page1.page.items.iter().map(|i| i.record.id.as_str()).collect::<Vec<_>>(),
        vec!["r5", "r4"]
    );
    q.cursor = page1.page.next_cursor.clone();
    let page2 = query_usage_logs(&db, &scope("p"), "host", &q, "UTC", now).unwrap();
    assert_eq!(
        page2.page.items.iter().map(|i| i.record.id.as_str()).collect::<Vec<_>>(),
        vec!["r3", "r2"]
    );
    q.cursor = page2.page.next_cursor.clone();
    let page3 = query_usage_logs(&db, &scope("p"), "host", &q, "UTC", now).unwrap();
    assert_eq!(
        page3.page.items.iter().map(|i| i.record.id.as_str()).collect::<Vec<_>>(),
        vec!["r1"]
    );
    assert!(page3.page.next_cursor.is_none());

    let range = UsageResolvedRange {
        start_unix_seconds: Some(UsageUnixSeconds(10)),
        end_unix_seconds: UsageUnixSeconds(20),
        time_zone: "UTC".into(),
    };
    let sources = query_usage_sources(&db, &scope("p"), "host", &range, &q.filter).unwrap();
    assert_eq!(sources.len(), page1.sources.len());
    assert_eq!(sources[0].app, page1.sources[0].app);
    assert_eq!(sources[0].kind, page1.sources[0].kind);
    assert_eq!(sources[0].counts, page1.sources[0].counts);
}

#[test]
fn codex_and_pi_snapshot_scans_fast_skip_unchanged_files_with_zero_writes() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize_usage_store(&mut db).unwrap();
    let dir = std::env::temp_dir().join(format!("shiju-snapshot-skip-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    // Codex rollout fast-skip test.
    let thread_id = "00000000-0000-4000-8000-000000000011";
    let codex_file = dir.join(format!("rollout-2026-11-08T10-00-00-{thread_id}.jsonl"));
    let codex_meta = serde_json::json!({
        "type": "session_meta",
        "timestamp": "2026-11-08T10:00:00Z",
        "payload": { "id": thread_id }
    });
    let codex_usage = serde_json::json!({
        "type": "event_msg",
        "timestamp": "2026-11-08T10:00:01Z",
        "payload": {
            "type": "token_count",
            "info": { "total_token_usage": { "input_tokens": 100, "output_tokens": 20 } }
        }
    });
    std::fs::write(&codex_file, format!("{codex_meta}\n{codex_usage}\n")).unwrap();
    let mut lineage =
        app_usage_codex::codex_lineage::CodexLineage::new(vec![codex_file.clone()]).unwrap();
    let codex_key = app_usage_store::cursors::UsageCursorKey {
        target_host: "host".into(),
        app: "codex".into(),
        instance_id: "inst".into(),
        file_identity: codex_file.file_name().unwrap().to_string_lossy().into_owned(),
    };
    let imported = app_usage::snapshot_scan::scan_codex_indexed(
        &mut db,
        &scope("p"),
        &codex_key,
        &codex_file,
        &mut lineage,
    )
    .unwrap();
    assert_eq!(imported, 1);
    let changes_before = db.total_changes();
    let repeat = app_usage::snapshot_scan::scan_codex_indexed(
        &mut db,
        &scope("p"),
        &codex_key,
        &codex_file,
        &mut lineage,
    )
    .unwrap();
    assert_eq!(repeat, 0);
    assert_eq!(db.total_changes(), changes_before);

    // Pi session fast-skip test.
    let pi_file = dir.join("pi-session.jsonl");
    let pi_content = concat!(
        "{\"type\":\"session\",\"id\":\"pi-sess\",\"timestamp\":\"2023-11-14T22:13:20Z\"}\n",
        "{\"type\":\"message\",\"id\":\"m1\",\"timestamp\":\"2023-11-14T22:13:21Z\",\"message\":{\"role\":\"assistant\",\"model\":\"m\",\"responseModel\":\"m\",\"usage\":{\"input\":10,\"output\":2}}}\n"
    );
    std::fs::write(&pi_file, pi_content).unwrap();
    let pi_key = app_usage_store::cursors::UsageCursorKey {
        target_host: "host".into(),
        app: "pi".into(),
        instance_id: "inst".into(),
        file_identity: "pi-session.jsonl".into(),
    };
    assert_eq!(
        app_usage::snapshot_scan::scan_pi(&mut db, &scope("p"), &pi_key, &pi_file).unwrap(),
        1
    );
    let changes_before = db.total_changes();
    assert_eq!(
        app_usage::snapshot_scan::scan_pi(&mut db, &scope("p"), &pi_key, &pi_file).unwrap(),
        0
    );
    assert_eq!(db.total_changes(), changes_before);

    let _ = std::fs::remove_dir_all(&dir);
}
