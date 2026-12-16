use super::*;
use KnowledgeReadAction::*;
use agent_database::GlobalDatabase;
use vw_api_transport::TenantScope;

fn tool(
    store: &SqliteKnowledgeStore,
    selected: &[String],
    action: KnowledgeReadAction,
) -> KnowledgeReadTool {
    let store = store.clone();
    let ids = selected.to_vec();
    KnowledgeReadTool { action, resolve: Arc::new(move || Ok((store.clone(), ids.clone()))) }
}

async fn run(tool: KnowledgeReadTool, args: Value) -> Value {
    assert!(tool.is_read_only());
    assert_eq!(tool.to_audit_input(&args), json!({}));
    let result = tool.execute(args).await.unwrap();
    assert!(result.success, "{:?}", result.error);
    serde_json::from_str(&result.output).unwrap()
}

async fn dataset(store: &SqliteKnowledgeStore, name: &str) -> String {
    store
        .create_dataset(
            serde_json::from_value(
                json!({"name":name,"indexing_mode":"economy","retrieval_mode":"full_text"}),
            )
            .unwrap(),
        )
        .await
        .unwrap()
        .id
}

#[tokio::test]
async fn chat_knowledge_read_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let db = GlobalDatabase::new(dir.path().join("knowledge.sqlite")).unwrap();
    let store =
        SqliteKnowledgeStore::new(db.clone(), TenantScope::new("platform", "a").unwrap()).unwrap();
    let other = SqliteKnowledgeStore::new(db, TenantScope::new("platform", "b").unwrap()).unwrap();
    dataset(&other, "同名").await;
    dataset(&store, "无关").await;
    let a = dataset(&store, "同名").await;
    let b = dataset(&store, "同名").await;
    let first = run(tool(&store, &[], List), json!({"name":"同名","limit":1})).await;
    let second = run(
        tool(&store, &[], List),
        json!({"name":"同名","offset":first["next_offset"],"limit":1}),
    )
    .await;
    assert_eq!(first["next_offset"], 1);
    assert!(second["next_offset"].is_null());
    let ids = [&first["items"][0]["dataset_id"], &second["items"][0]["dataset_id"]];
    assert!(ids.iter().any(|id| **id == a));
    assert!(ids.iter().any(|id| **id == b));
}

#[tokio::test]
async fn chat_knowledge_read() {
    let dir = tempfile::tempdir().unwrap();
    let db = GlobalDatabase::new(dir.path().join("knowledge.sqlite")).unwrap();
    let store = SqliteKnowledgeStore::new(db, TenantScope::new("platform", "a").unwrap()).unwrap();
    let a = dataset(&store, "A").await;
    let b = dataset(&store, "B").await;
    let selected = std::slice::from_ref(&a);
    for (id, name, enabled) in
        [(&a, "指南", true), (&a, "其他", true), (&a, "隐藏", false), (&b, "指南", true)]
    {
        let document = vw_api_knowledge::KnowledgeDocumentCreateRequest {
            name: name.into(),
            content: format!("中文阅读 refund {name}"),
            metadata: json!({}),
            enabled,
        };
        store.create_document(id.clone(), document).await.unwrap();
    }
    let docs = run(tool(&store, selected, Documents), json!({"dataset_id":a,"limit":1})).await;
    assert_eq!(docs["next_offset"], 1);
    let rest = run(tool(&store, selected, Documents), json!({"dataset_id":a,"offset":1})).await;
    assert_eq!(rest["items"].as_array().unwrap().len(), 1);
    assert_ne!(docs["items"][0]["document_id"], rest["items"][0]["document_id"]);
    let query = json!({"query":"refund"});
    let results = run(tool(&store, selected, Search), query.clone()).await;
    assert_eq!(results["chunks"].as_array().unwrap().len(), 2);
    let hit = &results["chunks"][0];
    assert_eq!(hit["dataset_id"], a);
    let mut args = json!({"dataset_id":a,"document_id":hit["document_id"],"chunk_id":hit["chunk_id"],"limit":2});
    for (scope, action, input) in [
        (&[][..], Search, query.clone()),
        (selected, Search, json!({"query":"refund","dataset_ids":[]})),
        (selected, Search, json!({"query":"refund","dataset_ids":[a,b]})),
        (selected, Documents, json!({"dataset_id":b})),
        (std::slice::from_ref(&b), Read, args.clone()),
        (&[][..], Read, args.clone()),
    ] {
        assert!(!tool(&store, scope, action).execute(input).await.unwrap().success);
    }
    let mut past_end = args.clone();
    past_end["offset"] = json!(10_000);
    let rejected = tool(&store, selected, Read).execute(past_end).await.unwrap();
    assert!(!rejected.success);
    assert!(rejected.output.is_empty());
    let first = run(tool(&store, selected, Read), args.clone()).await;
    assert_eq!(first["content"], "中文");
    args["offset"] = first["next_offset"].clone();
    assert_eq!(run(tool(&store, selected, Read), args.clone()).await["content"], "阅读");
    let id = hit["document_id"].as_str().unwrap().to_owned();
    store
        .update_document(
            id.clone(),
            vw_api_knowledge::KnowledgeDocumentPatchRequest {
                enabled: Some(false),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(!tool(&store, selected, Read).execute(args.clone()).await.unwrap().success);
    store.delete_document(id).await.unwrap();
    assert!(!tool(&store, selected, Read).execute(args).await.unwrap().success);
    store.delete_dataset(a.clone()).await.unwrap();
    assert!(!tool(&store, selected, Search).execute(query).await.unwrap().success);
}
