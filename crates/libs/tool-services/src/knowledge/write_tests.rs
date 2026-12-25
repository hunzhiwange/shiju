use super::*;
use agent_database::GlobalDatabase;
use vw_api_transport::TenantScope;

fn fixture() -> (tempfile::TempDir, Scope) {
    let dir = tempfile::tempdir().unwrap();
    let db = GlobalDatabase::new(dir.path().join("store.sqlite")).unwrap();
    let store = SqliteKnowledgeStore::new(db, TenantScope::new("platform", "a").unwrap()).unwrap();
    let scope = Scope {
        store,
        root: Some(dir.path().canonicalize().unwrap()),
        receipt: dir.path().join("receipts").join("call"),
        allowed: Arc::new(|_, _| true),
        approve: Arc::new(|_| Box::pin(async { true })),
    };
    (dir, scope)
}

async fn run(scope: &Scope, args: Value) -> ToolResult {
    let scope = scope.clone();
    let tool = KnowledgeWriteTool { resolve: Arc::new(move || Ok(scope.clone())) };
    assert!(!tool.is_read_only());
    assert!(!tool.to_audit_input(&args).to_string().contains("private draft"));
    tool.execute(args).await.unwrap()
}

#[tokio::test]
async fn chat_knowledge_write() {
    let (_dir, mut scope) = fixture();
    let args = json!({"name":"库","draft":"private draft"});
    assert!(!run(&scope, args.clone()).await.success);
    assert!(scope.store.list_datasets().await.unwrap().is_empty());
    let created = scope
        .store
        .create_dataset(serde_json::from_value(json!({"name":"库"})).unwrap())
        .await
        .unwrap()
        .id;
    scope.approve = Arc::new(|display| {
        Box::pin(async move {
            assert_eq!(display["name"], "库");
            assert_eq!(display["file_count"], 0);
            assert!(!display.to_string().contains("private draft"));
            false
        })
    });
    assert!(!run(&scope, args.clone()).await.success);
    assert!(scope.store.list_documents(created.clone()).await.unwrap().is_empty());
    assert!(!scope.receipt.exists());
    scope.approve = Arc::new(|_| Box::pin(async { true }));
    let first = run(&scope, args.clone()).await;
    assert!(first.success, "{:?}", first.error);
    let result: Value = serde_json::from_str(&first.output).unwrap();
    let id = result["dataset_id"].as_str().unwrap().to_owned();
    assert_eq!(id, created);
    let job = scope
        .store
        .get_index_job(result["items"][0]["job_id"].as_str().unwrap().into())
        .await
        .unwrap();
    assert_eq!(job.dataset_id, id);
    assert_eq!(run(&scope, args).await.output, first.output);
    assert_eq!(scope.store.list_datasets().await.unwrap().len(), 1);
    assert_eq!(scope.store.list_documents(id).await.unwrap().len(), 1);
}

#[tokio::test]
async fn chat_knowledge_write_ambiguous() {
    let (_dir, scope) = fixture();
    for _ in 0..2 {
        scope
            .store
            .create_dataset(serde_json::from_value(json!({"name":"库"})).unwrap())
            .await
            .unwrap();
    }
    let result = run(&scope, json!({"name":"库","draft":"private draft"})).await;
    let value: Value = serde_json::from_str(&result.output).unwrap();
    assert_eq!(value["candidate_ids"].as_array().unwrap().len(), 2);
    for dataset in scope.store.list_datasets().await.unwrap() {
        assert!(scope.store.list_documents(dataset.id).await.unwrap().is_empty());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn chat_knowledge_write_directory() {
    let (dir, scope) = fixture();
    let outside = tempfile::tempdir().unwrap();
    let folder = dir.path().join("files");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("ok.md"), "local").unwrap();
    std::fs::write(folder.join("bad.exe"), "bad").unwrap();
    std::fs::write(outside.path().join("secret.txt"), "private").unwrap();
    std::os::unix::fs::symlink(outside.path().join("secret.txt"), folder.join("link.txt")).unwrap();
    let id = scope
        .store
        .create_dataset(serde_json::from_value(json!({"name":"库"})).unwrap())
        .await
        .unwrap()
        .id;
    let args = json!({"dataset_id":id,"paths":["files"]});
    let first = run(&scope, args.clone()).await;
    let result: Value = serde_json::from_str(&first.output).unwrap();
    assert_eq!(result["items"].as_array().unwrap().len(), 3);
    assert_eq!(result["failed"], 2);
    assert_eq!(run(&scope, args).await.output, first.output);
    let docs = scope.store.list_documents(id).await.unwrap();
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].name, "ok.md");
}

#[tokio::test]
async fn chat_knowledge_write_interrupted_receipt() {
    let (_dir, scope) = fixture();
    scope
        .store
        .create_dataset(serde_json::from_value(json!({"name":"库"})).unwrap())
        .await
        .unwrap();
    let args = json!({"name":"库","draft":"private draft"});
    let first = run(&scope, args.clone()).await;
    let value: Value = serde_json::from_str(&first.output).unwrap();
    std::fs::remove_file(scope.receipt.join("result")).unwrap();
    let replay = run(&scope, args).await;
    let checked: Value = serde_json::from_str(&replay.output).unwrap();
    assert_eq!(checked["confirmed_document_ids"], json!([value["items"][0]["document_id"]]));
    assert_eq!(checked["warning"], UNKNOWN);
    let changed = run(&scope, json!({"name":"库","draft":"changed"})).await;
    assert!(!changed.success);
    assert_eq!(scope.store.list_datasets().await.unwrap().len(), 1);
    assert_eq!(
        scope
            .store
            .list_documents(value["dataset_id"].as_str().unwrap().into())
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn chat_knowledge_write_limits_and_policy() {
    let (dir, mut scope) = fixture();
    std::fs::write(dir.path().join("small.txt"), "1234").unwrap();
    std::fs::File::create(dir.path().join("large.md"))
        .unwrap()
        .set_len(MAX_IMPORT_FILE_BYTES as u64 + 1)
        .unwrap();
    assert!(scope.read("large.md", MAX_TOTAL).is_err());
    assert!(scope.read("small.txt", 3).is_err());
    assert!(scope.read("small.txt", 4).is_ok());
    assert!(scope.read("../small.txt", MAX_TOTAL).is_err());
    scope.allowed = Arc::new(|_, _| false);
    assert!(scope.read("small.txt", MAX_TOTAL).is_err());
}

#[tokio::test]
async fn chat_knowledge_write_partial_job_receipt() {
    let (_dir, scope) = fixture();
    let id = scope
        .store
        .create_dataset(serde_json::from_value(json!({"name":"库"})).unwrap())
        .await
        .unwrap()
        .id;
    let args = json!({"dataset_id":id,"draft":"private draft","paths":["other.md"]});
    fs::create_dir_all(&scope.receipt).unwrap();
    scope.save("request", &content_hash(&json!(["knowledge_import", args]).to_string())).unwrap();
    scope.save("dataset", &id).unwrap();
    let queued = scope.enqueue(&id, "draft.md", b"private draft", 0).await;
    assert!(queued["job_id"].is_string());
    scope.save_result(&id, vec![queued.clone(), json!({"file_index":0,"error":UNKNOWN})]).unwrap();
    let saved: Value =
        serde_json::from_slice(&fs::read(scope.receipt.join("result")).unwrap()).unwrap();
    assert_eq!(saved["dataset_id"], id);
    assert_eq!(saved["items"][0], queued);
    let replay = run(&scope, args).await;
    let checked: Value = serde_json::from_str(&replay.output).unwrap();
    assert_eq!(checked["items"][0], queued);
    assert_eq!(checked["confirmed_document_ids"], json!([queued["document_id"]]));
    assert_eq!(checked["warning"], UNKNOWN);
    assert_eq!(scope.store.list_documents(id).await.unwrap().len(), 1);
}

#[tokio::test]
async fn sync_requires_explicit_update_and_preserves_document_id() {
    let (dir, mut scope) = fixture();
    let path = dir.path().join("guide.md");
    fs::write(&path, "new version").unwrap();
    let id = scope
        .store
        .create_dataset(serde_json::from_value(json!({"name":"Docs"})).unwrap())
        .await
        .unwrap()
        .id;
    let source = content_hash(scope.checked("guide.md").unwrap().to_str().unwrap());
    let original = scope
        .store
        .create_document(
            id.clone(),
            vw_api_knowledge::KnowledgeDocumentCreateRequest {
                name: "guide.md".into(),
                content: "old version".into(),
                enabled: true,
                metadata: json!({"workspace_source":source,"workspace_digest":"old"}),
            },
        )
        .await
        .unwrap();
    let mut args = json!({"dataset_id":id,"paths":["guide.md"]});
    let first = run(&scope, args.clone()).await;
    assert_eq!(serde_json::from_str::<Value>(&first.output).unwrap()["failed"], 1);
    args["sync"] = json!(true);
    for field in ["updated", "unchanged"] {
        scope.receipt = dir.path().join("receipts").join(field);
        let result = run(&scope, args.clone()).await;
        let response: Value = serde_json::from_str(&result.output).unwrap();
        assert_eq!(response["items"][0][field], true);
        assert_eq!(response["queued"], 0);
        assert_eq!(response["items"][0]["document_id"], original.id);
    }
    let docs = scope.store.list_documents(id).await.unwrap();
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].content_hash, content_hash("new version"));
}
