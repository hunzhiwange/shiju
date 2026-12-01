use super::*;
use crate::native::ModelsCache;
use cache::{run_without_proxy, spawn_http};
use std::{io::Write, sync::Arc};

const CHATGPT: &str = r#"{"id":"openai-chatgpt","models":{"shared":{"id":"shared","type":"chat","name":"ChatGPT Shared","capabilities":{"reasoning":{"supported":true,"effort":["none","low"]},"service_tier":["priority"]},"experimental":{"modes":{"fast":{"service_tier":"priority","body":{"service_tier":"priority","secret":"hidden"}}}},"api":{"responses":{"base_url":"https://untrusted.test"}}},"private":{"id":"private","type":"embedding"}}}"#;
const CODEX: &str = r#"{"id":"openai-codex","models":{"shared":{"id":"shared","type":"chat","name":"Codex Shared","capabilities":{"reasoning":{"supported":true,"effort":["high"]}}}}}"#;

fn serve(
    profile: SubscriptionProfile,
    status: &str,
    body: &str,
) -> (String, std::thread::JoinHandle<()>) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let (url, server) = spawn_http(move |mut stream, request| {
        assert!(request.starts_with(&format!(
            "GET /experimental/v2.0/providers/{}.json HTTP/",
            profile.provider_id()
        )));
        stream.write_all(response.as_bytes()).unwrap();
    });
    (url.trim_end_matches("/api.json").to_owned(), server)
}

#[tokio::test]
async fn subscription_catalog_keeps_profiles_and_sources_isolated() {
    if run_without_proxy(
        "models_tests::subscription_catalog_tests::subscription_catalog_keeps_profiles_and_sources_isolated",
    ) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let (source, server) = serve(SubscriptionProfile::ChatGpt, "200 OK", CHATGPT);
    let chat =
        Arc::new(ModelsCache::subscription(dir.path(), &source, SubscriptionProfile::ChatGpt));
    let chat_snapshot = chat.subscription_snapshot(false, false).await;
    server.join().unwrap();

    let chat_models = &chat_snapshot.providers["openai-chatgpt"].models;
    let model = &chat_models["shared"];
    assert_eq!(chat_models.len(), 1);
    assert_eq!(
        model.reasoning_options.as_deref(),
        Some([ReasoningOption::Effort { values: vec!["none".into(), "low".into()] }].as_slice())
    );
    assert_eq!(
        model.variants.as_ref().unwrap()["fast"],
        HashMap::from([("service_tier".into(), serde_json::json!("priority"))])
    );
    assert!(model.provider.is_none());
    assert_eq!(chat.subscription_snapshot(false, true).await.providers.len(), 1);

    let (other_source, server) = serve(SubscriptionProfile::Codex, "200 OK", CODEX);
    let codex =
        Arc::new(ModelsCache::subscription(dir.path(), &other_source, SubscriptionProfile::Codex));
    let codex_snapshot = codex.subscription_snapshot(false, false).await;
    server.join().unwrap();
    let model = &codex_snapshot.providers["openai-codex"].models["shared"];
    assert_eq!(model.name, "Codex Shared");
    assert_eq!(
        model.reasoning_options.as_deref(),
        Some([ReasoningOption::Effort { values: vec!["high".into()] }].as_slice())
    );
    let wrong_profile =
        Arc::new(ModelsCache::subscription(dir.path(), &source, SubscriptionProfile::Codex));
    let wrong_source = Arc::new(ModelsCache::subscription(
        dir.path(),
        &other_source,
        SubscriptionProfile::ChatGpt,
    ));
    assert!(wrong_profile.subscription_snapshot(false, true).await.providers.is_empty());
    assert!(wrong_source.subscription_snapshot(false, true).await.providers.is_empty());
    assert!(!dir.path().join("models.json").exists());
}

#[tokio::test]
async fn subscription_catalog_keeps_valid_snapshot_on_missing_or_failed_refresh() {
    if run_without_proxy(
        "models_tests::subscription_catalog_tests::subscription_catalog_keeps_valid_snapshot_on_missing_or_failed_refresh",
    ) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (status, body) in [
        ("503 Unavailable", ""),
        ("200 OK", CODEX),
        ("200 OK", r#"{"id":"openai-chatgpt","models":{}}"#),
    ] {
        let (source, server) = serve(SubscriptionProfile::ChatGpt, status, body);
        let warm =
            Arc::new(ModelsCache::subscription(dir.path(), &source, SubscriptionProfile::ChatGpt));
        warm.install_for_subscription_test(CHATGPT.as_bytes()).unwrap();
        let snapshot = warm.subscription_snapshot(true, false).await;
        server.join().unwrap();
        assert_eq!(snapshot.providers["openai-chatgpt"].models["shared"].name, "ChatGPT Shared");
        let reopened =
            Arc::new(ModelsCache::subscription(dir.path(), &source, SubscriptionProfile::ChatGpt));
        let disk = reopened.subscription_snapshot(false, true).await;
        assert_eq!(disk.providers["openai-chatgpt"].models["shared"].name, "ChatGPT Shared");
        let cold =
            Arc::new(ModelsCache::subscription(dir.path(), &source, SubscriptionProfile::Codex));
        assert!(cold.subscription_snapshot(false, true).await.providers.is_empty());
    }
}
