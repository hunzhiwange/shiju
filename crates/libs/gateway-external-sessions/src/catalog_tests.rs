use super::*;

fn test_scope(project: &str) -> ProjectScope {
    ProjectScope::new(TenantScope::default(), vw_api_transport::ProjectId::from(project))
        .expect("valid project scope")
}

#[test]
fn snapshots_deletion_attempted_evicts_only_matching_binding() {
    let snapshots = Snapshots::default();
    let project_a = test_scope("proj-a");
    let project_b = test_scope("proj-b");
    let catalog_a = Catalog::from_batches(
        project_a.clone(),
        std::iter::empty::<Result<Vec<SessionMeta>, String>>(),
    )
    .expect("empty catalog a");
    let catalog_b = Catalog::from_batches(
        project_b.clone(),
        std::iter::empty::<Result<Vec<SessionMeta>, String>>(),
    )
    .expect("empty catalog b");

    {
        let mut store = snapshots.0.lock().expect("lock snapshots");
        store.insert(
            "snap-a".to_string(),
            Arc::new(Snapshot {
                project: project_a.clone(),
                principal: "user".into(),
                host: "local".into(),
                bindings: vec![(SessionProvider::Claude, "inst-1".into(), PathBuf::from("/tmp/a"))],
                catalog: Mutex::new(catalog_a),
                groups: Vec::new(),
                truncated: false,
                created: Instant::now(),
            }),
        );
        store.insert(
            "snap-b".to_string(),
            Arc::new(Snapshot {
                project: project_b.clone(),
                principal: "user".into(),
                host: "local".into(),
                bindings: vec![(SessionProvider::Codex, "inst-2".into(), PathBuf::from("/tmp/b"))],
                catalog: Mutex::new(catalog_b),
                groups: Vec::new(),
                truncated: false,
                created: Instant::now(),
            }),
        );
    }

    let deleted_identity = ExternalSessionIdentity {
        scope: project_a,
        target_host: "local".into(),
        instance_id: "inst-1".into(),
        provider: SessionProvider::Claude,
        session_id: ExternalSessionId("sess-1".into()),
        source: SessionSource::File { relative_path: "projects/demo/sess-1.jsonl".into() },
    };
    snapshots.deletion_attempted(&deleted_identity).expect("deletion invalidation should succeed");

    let store = snapshots.0.lock().expect("lock snapshots");
    assert!(!store.contains_key("snap-a"));
    assert!(store.contains_key("snap-b"));
}
