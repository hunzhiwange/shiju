use super::*;
use agent_database::GlobalDatabase;
use vw_api_knowledge::KnowledgeDocumentImportRequest;
use vw_api_transport::TenantScope;

async fn fixture() -> (tempfile::TempDir, GlobalDatabase, Scope, String) {
    let dir = tempfile::tempdir().unwrap();
    let db = GlobalDatabase::new(dir.path().join("store.sqlite")).unwrap();
    let store =
        SqliteKnowledgeStore::new(db.clone(), TenantScope::new("platform", "a").unwrap()).unwrap();
    let id = store
        .create_dataset(serde_json::from_value(json!({"name":"test"})).unwrap())
        .await
        .unwrap()
        .id;
    let scope = Scope {
        store,
        selected: vec![id.clone()],
        receipts: Some(dir.path().join("turn")),
        approve: Arc::new(|_| Box::pin(async { true })),
        cancelled: Arc::new(|| false),
    };
    (dir, db, scope, id)
}

async fn enqueue(scope: &Scope, id: &str, data: &str) -> Value {
    let queued = scope
        .store
        .enqueue_import(
            id.into(),
            KnowledgeDocumentImportRequest {
                filename: "doc.txt".into(),
                mime_type: None,
                content_base64: data.into(),
                metadata: json!({}),
                enabled: true,
            },
        )
        .await
        .unwrap();
    json!({"dataset_id":id,"document_id":queued.document.id,"job_id":queued.job.id})
}

async fn run(scope: &Scope, action: KnowledgeIndexAction, input: Value) -> ResultOf<Value> {
    let scope = scope.clone();
    let tool = KnowledgeIndexTool { action, resolve: Arc::new(move || Ok(scope.clone())) };
    assert_eq!(tool.is_read_only(), action == KnowledgeIndexAction::Status);
    tool.invoke(input).await
}
use KnowledgeIndexAction::{Reindex, Status};

#[tokio::test]
async fn chat_knowledge_index() {
    let (_dir, _db, scope, id) = fixture().await;
    let job = enqueue(&scope, &id, "aGVsbG8=").await;
    assert_eq!(run(&scope, Status, job.clone()).await.unwrap()["status"], "queued");
    let pending = json!({"dataset_id":id,"document_id":job["document_id"]});
    assert_eq!(run(&scope, Status, pending.clone()).await.unwrap()["status"], "pending");
    assert_eq!(run(&scope, Reindex, pending).await.unwrap()["skipped"], 1);
    scope.store.process_next_index_job().await.unwrap().unwrap();
    assert_eq!(run(&scope, Status, job.clone()).await.unwrap()["status"], "completed");
    let doc = job["document_id"].as_str().unwrap().to_owned();
    let count = scope.store.list_chunks(doc.clone()).await.unwrap().len();
    assert!(count > 0);
    for _ in 0..2 {
        let result =
            run(&scope, Reindex, json!({"dataset_id":id,"document_id":doc})).await.unwrap();
        assert_eq!(result["succeeded"], 1);
        assert!(result.get("job_id").is_none());
        assert_eq!(scope.store.list_chunks(doc.clone()).await.unwrap().len(), count);
    }
}

#[tokio::test]
async fn chat_knowledge_index_scope() {
    let (_dir, db, mut scope, id) = fixture().await;
    let job = enqueue(&scope, &id, "aGVsbG8=").await;
    let other = scope
        .store
        .create_dataset(serde_json::from_value(json!({"name":"other"})).unwrap())
        .await
        .unwrap()
        .id;
    scope.selected.push(other.clone());
    assert!(run(&scope, Status, json!({"dataset_id":other,"job_id":job["job_id"]})).await.is_err());
    assert!(
        run(&scope, Reindex, json!({"dataset_id":other,"document_id":job["document_id"]}))
            .await
            .is_err()
    );
    scope.selected.clear();
    assert!(run(&scope, Status, job.clone()).await.is_err());
    let receipt = scope.receipts.as_ref().unwrap().join("call");
    std::fs::create_dir_all(&receipt).unwrap();
    std::fs::write(receipt.join("result"), json!({"dataset_id":id,"items":[job]}).to_string())
        .unwrap();
    assert_eq!(
        run(&scope, Status, json!({"job_id":job["job_id"]})).await.unwrap()["status"],
        "queued"
    );
    assert!(run(&scope, Reindex, json!({"dataset_id":id})).await.is_err());
    scope.selected.push(id.clone());
    scope.store =
        SqliteKnowledgeStore::new(db, TenantScope::new("platform", "b").unwrap()).unwrap();
    assert!(run(&scope, Status, job).await.is_err());
    assert!(run(&scope, Reindex, json!({"dataset_id":id})).await.is_err());
}

#[tokio::test]
async fn chat_knowledge_index_failure_and_partial() {
    let (_dir, db, mut scope, id) = fixture().await;
    enqueue(&scope, &id, "aGVsbG8=").await;
    scope.store.process_next_index_job().await.unwrap().unwrap();
    let bad = enqueue(&scope, &id, "IA==").await;
    for _ in 0..3 {
        db.connect()
            .unwrap()
            .execute("UPDATE knowledge_index_jobs SET retry_after_ms=0", [])
            .unwrap();
        let job = scope.store.process_next_index_job().await.unwrap().unwrap();
        if job.status == KnowledgeIndexJobStatus::Failed {
            break;
        }
    }
    let result = run(&scope, Status, bad).await.unwrap();
    assert_eq!(result["status"], "failed");
    assert_eq!(result["retryable"], true);
    let args = json!({"dataset_id":id});
    let result = run(&scope, Reindex, args.clone()).await.unwrap();
    assert_eq!(result["succeeded"], 1);
    assert_eq!(result["failed"], 1);
    scope.cancelled = Arc::new(|| true);
    assert_eq!(run(&scope, Reindex, args.clone()).await.unwrap()["remaining"], 2);
    scope.cancelled = Arc::new(|| false);
    scope.approve = Arc::new(|_| Box::pin(async { false }));
    assert!(run(&scope, Reindex, args).await.is_err());
}
