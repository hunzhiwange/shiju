use super::*;
use memory_types::memory::MemoryCategory;
use memory_sqlite::memory::sqlite::SqliteMemory;
use agent_security::{AutonomyLevel, SecurityPolicy};
use serde_json::json;
use tempfile::TempDir;

fn test_security() -> Arc<SecurityPolicy> {
    Arc::new(SecurityPolicy::default())
}

fn test_mem() -> (TempDir, Arc<dyn Memory>) {
    let tmp = TempDir::new().unwrap();
    let mem = SqliteMemory::new(tmp.path()).unwrap();
    (tmp, Arc::new(mem))
}

#[test]
fn name_and_schema() {
    let (_tmp, mem) = test_mem();
    let tool = MemoryStoreTool::new(mem, test_security());

    assert_eq!(tool.name(), "memory_store");

    let schema = tool.parameters_schema();
    assert!(schema["properties"]["key"].is_object());
    assert!(schema["properties"]["content"].is_object());
}

#[tokio::test]
async fn store_core() {
    let (_tmp, mem) = test_mem();
    let tool = MemoryStoreTool::new(mem.clone(), test_security());

    let result = tool.execute(json!({"key": "lang", "content": "Prefers Rust"})).await.unwrap();
    assert!(result.success);
    assert!(result.output.contains("lang"));

    let entry = mem.get("lang").await.unwrap();
    assert!(entry.is_some());
    assert_eq!(entry.unwrap().content, "Prefers Rust");
}

#[tokio::test]
async fn store_with_category() {
    let (_tmp, mem) = test_mem();
    let tool = MemoryStoreTool::new(mem.clone(), test_security());

    let result = tool
        .execute(json!({"key": "note", "content": "Fixed bug", "category": "daily"}))
        .await
        .unwrap();

    assert!(result.success);
}

#[tokio::test]
async fn store_with_custom_category() {
    let (_tmp, mem) = test_mem();
    let tool = MemoryStoreTool::new(mem.clone(), test_security());

    let result = tool
        .execute(
            json!({"key": "proj_note", "content": "Uses async runtime", "category": "project"}),
        )
        .await
        .unwrap();
    assert!(result.success);

    let entry = mem.get("proj_note").await.unwrap().unwrap();
    assert_eq!(entry.content, "Uses async runtime");
    assert_eq!(entry.category, MemoryCategory::Custom("project".into()));
}

#[tokio::test]
async fn store_missing_key() {
    let (_tmp, mem) = test_mem();
    let tool = MemoryStoreTool::new(mem, test_security());

    let result = tool.execute(json!({"content": "no key"})).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn store_missing_content() {
    let (_tmp, mem) = test_mem();
    let tool = MemoryStoreTool::new(mem, test_security());

    let result = tool.execute(json!({"key": "no_content"})).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn store_blocked_in_readonly_mode() {
    let (_tmp, mem) = test_mem();

    let readonly =
        Arc::new(SecurityPolicy { autonomy: AutonomyLevel::ReadOnly, ..SecurityPolicy::default() });
    let tool = MemoryStoreTool::new(mem.clone(), readonly);

    let result = tool.execute(json!({"key": "lang", "content": "Prefers Rust"})).await.unwrap();

    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("read-only mode"));

    assert!(mem.get("lang").await.unwrap().is_none());
}
