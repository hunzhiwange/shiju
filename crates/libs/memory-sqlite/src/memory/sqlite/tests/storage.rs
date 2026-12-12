use super::*;
use crate::memory::MemoryCategory;

#[tokio::test]
async fn sqlite_name() {
    let (_tmp, mem) = temp_sqlite();
    assert_eq!(mem.name(), "sqlite");
}

#[tokio::test]
async fn sqlite_health() {
    let (_tmp, mem) = temp_sqlite();
    assert!(mem.health_check().await);
}

#[tokio::test]
async fn sqlite_store_and_get() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("user_lang", "Prefers Rust", MemoryCategory::Core, None).await.unwrap();

    let entry = mem.get("user_lang").await.unwrap();
    assert!(entry.is_some());
    let entry = entry.unwrap();
    assert_eq!(entry.key, "user_lang");
    assert_eq!(entry.content, "Prefers Rust");
    assert_eq!(entry.category, MemoryCategory::Core);
}

#[tokio::test]
async fn sqlite_store_upsert() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("pref", "likes Rust", MemoryCategory::Core, None).await.unwrap();
    mem.store("pref", "loves Rust", MemoryCategory::Core, None).await.unwrap();

    let entry = mem.get("pref").await.unwrap().unwrap();
    assert_eq!(entry.content, "loves Rust");
    assert_eq!(mem.count().await.unwrap(), 1);
}

#[tokio::test]
async fn sqlite_forget() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("temp", "temporary data", MemoryCategory::Conversation, None).await.unwrap();
    assert_eq!(mem.count().await.unwrap(), 1);

    let removed = mem.forget("temp").await.unwrap();
    assert!(removed);
    assert_eq!(mem.count().await.unwrap(), 0);
}

#[tokio::test]
async fn sqlite_forget_nonexistent() {
    let (_tmp, mem) = temp_sqlite();
    let removed = mem.forget("nope").await.unwrap();
    assert!(!removed);
}

#[tokio::test]
async fn sqlite_list_all() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "one", MemoryCategory::Core, None).await.unwrap();
    mem.store("b", "two", MemoryCategory::Daily, None).await.unwrap();
    mem.store("c", "three", MemoryCategory::Conversation, None).await.unwrap();

    let all = mem.list(None, None).await.unwrap();
    assert_eq!(all.len(), 3);
}

#[tokio::test]
async fn sqlite_list_by_category() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("a", "core1", MemoryCategory::Core, None).await.unwrap();
    mem.store("b", "core2", MemoryCategory::Core, None).await.unwrap();
    mem.store("c", "daily1", MemoryCategory::Daily, None).await.unwrap();

    let core = mem.list(Some(&MemoryCategory::Core), None).await.unwrap();
    assert_eq!(core.len(), 2);

    let daily = mem.list(Some(&MemoryCategory::Daily), None).await.unwrap();
    assert_eq!(daily.len(), 1);
}

#[tokio::test]
async fn sqlite_count_empty() {
    let (_tmp, mem) = temp_sqlite();
    assert_eq!(mem.count().await.unwrap(), 0);
}

#[tokio::test]
async fn sqlite_get_nonexistent() {
    let (_tmp, mem) = temp_sqlite();
    assert!(mem.get("nope").await.unwrap().is_none());
}

#[tokio::test]
async fn sqlite_db_persists() {
    let tmp = TempDir::new().unwrap();

    {
        let mem = SqliteMemory::new(tmp.path()).unwrap();
        mem.store("persist", "I survive restarts", MemoryCategory::Core, None).await.unwrap();
    }

    let mem2 = SqliteMemory::new(tmp.path()).unwrap();
    let entry = mem2.get("persist").await.unwrap();
    assert!(entry.is_some());
    assert_eq!(entry.unwrap().content, "I survive restarts");
}

#[tokio::test]
async fn sqlite_category_roundtrip() {
    let (_tmp, mem) = temp_sqlite();
    let categories = [
        MemoryCategory::Core,
        MemoryCategory::Daily,
        MemoryCategory::Conversation,
        MemoryCategory::Custom("project".into()),
    ];

    for (i, cat) in categories.iter().enumerate() {
        let category: MemoryCategory = (*cat).clone();
        mem.store(&format!("k{i}"), &format!("v{i}"), category, None).await.unwrap();
    }

    for (i, cat) in categories.iter().enumerate() {
        let entry = mem.get(&format!("k{i}")).await.unwrap().unwrap();
        assert_eq!(&entry.category, cat);
    }
}

#[tokio::test]
async fn store_empty_content() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("empty", "", MemoryCategory::Core, None).await.unwrap();
    let entry = mem.get("empty").await.unwrap().unwrap();
    assert_eq!(entry.content, "");
}

#[tokio::test]
async fn store_empty_key() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("", "content for empty key", MemoryCategory::Core, None).await.unwrap();
    let entry = mem.get("").await.unwrap().unwrap();
    assert_eq!(entry.content, "content for empty key");
}

#[tokio::test]
async fn store_very_long_content() {
    let (_tmp, mem) = temp_sqlite();
    let long_content = "x".repeat(100_000);
    mem.store("long", &long_content, MemoryCategory::Core, None).await.unwrap();
    let entry = mem.get("long").await.unwrap().unwrap();
    assert_eq!(entry.content.len(), 100_000);
}

#[tokio::test]
async fn store_unicode_and_emoji() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("emoji_key_🦀", "こんにちは 🚀 Ñoño", MemoryCategory::Core, None).await.unwrap();
    let entry = mem.get("emoji_key_🦀").await.unwrap().unwrap();
    assert_eq!(entry.content, "こんにちは 🚀 Ñoño");
}

#[tokio::test]
async fn store_content_with_newlines_and_tabs() {
    let (_tmp, mem) = temp_sqlite();
    let content = "line1\nline2\ttab\rcarriage\n\nnewparagraph";
    mem.store("whitespace", content, MemoryCategory::Core, None).await.unwrap();
    let entry = mem.get("whitespace").await.unwrap().unwrap();
    assert_eq!(entry.content, content);
}

#[tokio::test]
async fn list_custom_category() {
    let (_tmp, mem) = temp_sqlite();
    mem.store("c1", "custom1", MemoryCategory::Custom("project".into()), None).await.unwrap();
    mem.store("c2", "custom2", MemoryCategory::Custom("project".into()), None).await.unwrap();
    mem.store("c3", "other", MemoryCategory::Core, None).await.unwrap();

    let project = mem.list(Some(&MemoryCategory::Custom("project".into())), None).await.unwrap();
    assert_eq!(project.len(), 2);
}

#[tokio::test]
async fn list_empty_db() {
    let (_tmp, mem) = temp_sqlite();
    let all = mem.list(None, None).await.unwrap();
    assert!(all.is_empty());
}
