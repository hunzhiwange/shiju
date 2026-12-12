use super::*;
use crate::memory::MemoryCategory;

#[tokio::test]
async fn sqlite_concurrent_writes_no_data_loss() {
    let (_tmp, mem) = temp_sqlite();
    let mem = std::sync::Arc::new(mem);

    let mut handles = Vec::new();
    for i in 0..10 {
        let mem = std::sync::Arc::clone(&mem);
        handles.push(tokio::spawn(async move {
            mem.store(
                &format!("concurrent_key_{i}"),
                &format!("value_{i}"),
                MemoryCategory::Core,
                None,
            )
            .await
            .unwrap();
        }));
    }

    for handle in handles {
        handle.await.unwrap();
    }

    let count = mem.count().await.unwrap();
    assert_eq!(count, 10, "all 10 concurrent writes must succeed without data loss");
}

#[tokio::test]
async fn sqlite_concurrent_read_write_no_panic() {
    let (_tmp, mem) = temp_sqlite();
    let mem = std::sync::Arc::new(mem);

    mem.store("shared_key", "initial", MemoryCategory::Core, None).await.unwrap();

    let mut handles = Vec::new();

    for _ in 0..5 {
        let mem = std::sync::Arc::clone(&mem);
        handles.push(tokio::spawn(async move {
            let _ = mem.get("shared_key").await.unwrap();
        }));
    }

    for i in 0..5 {
        let mem = std::sync::Arc::clone(&mem);
        handles.push(tokio::spawn(async move {
            mem.store(&format!("key_{i}"), &format!("val_{i}"), MemoryCategory::Core, None)
                .await
                .unwrap();
        }));
    }

    for handle in handles {
        handle.await.unwrap();
    }

    assert_eq!(mem.count().await.unwrap(), 6);
}
