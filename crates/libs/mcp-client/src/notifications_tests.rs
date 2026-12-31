use super::*;
use std::sync::atomic::AtomicUsize;

fn sample_tool(name: &str) -> Tool {
    let schema = serde_json::json!({"type": "object"});
    Tool::new(name.to_string(), format!("desc for {name}"), schema.as_object().unwrap().clone())
}

#[tokio::test]
async fn binding_tracks_live_revision_connection_identity_and_close() {
    let closed = CancellationToken::new();
    let catalogs = Arc::new(McpCatalogs::new(closed));
    assert!(catalogs.binding().is_none());
    assert!(!catalogs.supports_tool_list_changed());

    catalogs.supports_tool_list_changed.store(true, Ordering::Release);
    let fetches = Arc::new(AtomicUsize::new(0));
    let listed = catalogs
        .tools
        .list(true, Duration::from_secs(5), &catalogs.closed, || {
            let fetches = Arc::clone(&fetches);
            async move {
                fetches.fetch_add(1, Ordering::SeqCst);
                Ok(vec![sample_tool("alpha")])
            }
        })
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(fetches.load(Ordering::SeqCst), 1);

    // Cache hit when cacheable and revision unchanged.
    let cached = catalogs
        .tools
        .list(true, Duration::from_secs(5), &catalogs.closed, || {
            let fetches = Arc::clone(&fetches);
            async move {
                fetches.fetch_add(1, Ordering::SeqCst);
                Ok(vec![sample_tool("beta")])
            }
        })
        .await
        .unwrap();
    assert!(Arc::ptr_eq(&listed, &cached));
    assert_eq!(fetches.load(Ordering::SeqCst), 1);

    let binding = catalogs.binding().expect("binding after list");
    assert_eq!(binding.revision(), 0);
    assert!(binding.supports_list_changed());
    assert!(binding.is_same_connection(&catalogs));
    assert!(binding.is_live_revision_unchanged());

    let other = Arc::new(McpCatalogs::new(CancellationToken::new()));
    assert!(!binding.is_same_connection(&other));

    catalogs.tools_changed();
    assert_eq!(catalogs.tools_revision(), 1);
    assert!(!binding.is_live_revision_unchanged());

    catalogs.close();
    assert!(!binding.is_same_connection(&catalogs));
    assert!(!binding.is_live_revision_unchanged());
}
