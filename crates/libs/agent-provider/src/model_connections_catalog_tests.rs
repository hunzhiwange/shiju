use super::super::catalog::run_isolated_in;
use super::*;

#[tokio::test]
async fn model_connections_catalog_requires_reselection_for_missing_saved_default() {
    if run_isolated_in(
        module_path!(),
        "model_connections_catalog_requires_reselection_for_missing_saved_default",
    )
    .await
    {
        return;
    }
    ensure_host();
    config::update(serde_json::json!({
        "default_model": "catalog-missing/removed",
        "providers": {"catalog-missing": {
            "api": "https://example.test/v1", "models": {"available": {"status": "active"}}
        }}
    }))
    .await
    .unwrap();
    invalidate_cache().await;
    let error = default_model().await.expect_err("removed model must require reselection");
    assert!(error.contains("重新选择"), "{error}");
}

use crate::model_catalog::{
    AuthorizedModels, ConnectionCatalog, ConnectionCatalogCache, ConnectionCatalogKey,
    ConnectionCatalogs, SubscriptionProfile,
};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::Notify,
};
use vw_api_transport::{TenantScope, UserId};

async fn account_endpoint(
    model: &'static str,
    entered: Arc<Notify>,
    resume: Arc<Notify>,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = BufReader::new(stream);
        let mut request = String::new();
        stream.read_line(&mut request).await.unwrap();
        assert_eq!(request, "GET /v1/models HTTP/1.1\r\n");
        loop {
            request.clear();
            assert_ne!(stream.read_line(&mut request).await.unwrap(), 0);
            if request == "\r\n" {
                break;
            }
        }
        entered.notify_one();
        resume.notified().await;
        let body = serde_json::json!({ "data": [{ "id": "shared" }, { "id": model }] }).to_string();
        stream
            .get_mut()
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
            .await
            .unwrap();
    });
    (endpoint, server)
}

fn binding(connection_id: &str, method_id: &str) -> ConnectionCatalogKey {
    ConnectionCatalogKey {
        scope: TenantScope::default(),
        host: "fixture-host".into(),
        directory: "fixture-project".into(),
        provider_id: "catalog-subscription".into(),
        connection_id: connection_id.into(),
        method_id: method_id.into(),
        binding_revision: "1".into(),
        endpoint_revision: None,
    }
}

#[test]
fn custom_protocols_apply_to_the_authorized_manual_deployment() {
    use crate::model_catalog::{ConnectionCatalogSnapshot, project_connections};
    use serde_json::json;

    let base = "http://127.0.0.1:8555/v1";
    let configured = json!({
        "api": base,
        "api_protocols": {
            "enabled": ["chat", "messages", "responses"],
            "declared_on": "2026-12-19"
        }
    });
    let provider = model_state::from_models_dev_provider(
        serde_json::from_value(json!({
            "id": "splash",
            "name": "Splash",
            "api": base,
            "models": { "model": { "id": "model", "name": "Model" } }
        }))
        .unwrap(),
    );
    let mut key = binding("local", "api-key");
    key.provider_id = provider.id.clone();

    for authorized_base in [base, "http://127.0.0.1:8555/other/v1"] {
        let mut runtime =
            State { providers: HashMap::from([(provider.id.clone(), provider.clone())]) };
        let mut settings = State { providers: runtime.providers.clone() };
        let endpoint = ApiInfo {
            id: String::new(),
            url: authorized_base.into(),
            adapter: "openai-compatible".into(),
            protocols: None,
        };
        let connections = ConnectionCatalogs::from([(
            provider.id.clone(),
            ConnectionCatalog::Selected {
                key: key.clone(),
                snapshot: ConnectionCatalogSnapshot::static_models(
                    AuthorizedModels::with_endpoint(
                        ["model".into()].into_iter().collect(),
                        endpoint,
                    ),
                ),
                public_metadata: None,
                profile: None,
            },
        )]);
        project_connections(
            &mut runtime,
            &mut settings,
            &connections,
            &[(provider.id.clone(), configured.clone())],
        );
        let model = &runtime.providers["splash"].models["model"];
        assert_eq!(model.api.url, authorized_base);
        assert_eq!(model.connection().unwrap().id, "local");
        if authorized_base == base {
            let endpoints = model.api.protocols.as_ref().unwrap();
            assert_eq!(
                endpoints.iter().map(|endpoint| endpoint.url.as_str()).collect::<Vec<_>>(),
                [
                    "http://127.0.0.1:8555/v1/chat/completions",
                    "http://127.0.0.1:8555/v1/messages",
                    "http://127.0.0.1:8555/v1/responses",
                ],
            );
        } else {
            assert!(model.api.protocols.is_none());
        }
    }
}

fn profile_metadata(profile: SubscriptionProfile) -> Arc<provider_model_cache::ModelsSnapshot> {
    let id = profile.provider_id();
    let effort = match profile {
        SubscriptionProfile::ChatGpt => "low",
        SubscriptionProfile::Codex => "high",
    };
    let provider = serde_json::from_value(serde_json::json!({
        "id": id,
        "api": "https://public-metadata-does-not-authorize-routing.invalid",
        "models": {"shared": {
            "id": "shared", "name": "Shared model", "reasoning": true,
            "reasoning_options": [{"type": "effort", "values": [effort]}],
            "variants": {"fast": {"service_tier": "priority"}}
        }}
    }))
    .unwrap();
    Arc::new(provider_model_cache::ModelsSnapshot {
        providers: HashMap::from([(id.to_owned(), provider)]),
        fetched_at: None,
    })
}

#[tokio::test]
async fn model_connections_catalog_late_discovery_never_republishes_the_previous_account() {
    if run_isolated_in(
        module_path!(),
        "model_connections_catalog_late_discovery_never_republishes_the_previous_account",
    )
    .await
    {
        return;
    }
    ensure_host();
    config::update(serde_json::json!({
        "providers": {"catalog-subscription": {
            "api": "https://legacy-unselected.invalid/v1",
            "models": {
                "shared": {
                    "status": "active",
                    "name": "User's alias",
                    "headers": {"Authorization": "private-fixture"},
                    "options": {"temperature": 0.1}
                },
                "saved-but-unavailable": {"status": "active"}
            }
        }}
    }))
    .await
    .unwrap();
    invalidate_cache().await;

    let entered_a = Arc::new(Notify::new());
    let resume_a = Arc::new(Notify::new());
    let resume_b = Arc::new(Notify::new());
    resume_b.notify_one();
    let (endpoint_a, server_a) =
        account_endpoint("only-a", entered_a.clone(), resume_a.clone()).await;
    let (endpoint_b, server_b) =
        account_endpoint("only-b", Arc::new(Notify::new()), resume_b).await;
    let selected_b = Arc::new(AtomicBool::new(false));
    let cache = Arc::new(ConnectionCatalogCache::default());
    let boundary = {
        let selected_b = selected_b.clone();
        let (endpoint_a, endpoint_b) = (endpoint_a.clone(), endpoint_b.clone());
        Arc::new(move |discover: bool, _: bool| -> agent_project::BoxFuture<_> {
            let (key, profile, endpoint) = if selected_b.load(Ordering::SeqCst) {
                (binding("b", "codex-browser"), SubscriptionProfile::Codex, endpoint_b.clone())
            } else {
                (binding("a", "chatgpt-oauth"), SubscriptionProfile::ChatGpt, endpoint_a.clone())
            };
            let cache = cache.clone();
            Box::pin(async move {
                if discover && cache.read(&key).is_none() {
                    let pending = cache.begin(key.clone()).expect("first account discovery");
                    let ids = provider_model_discovery::discover_openai_compatible_models(
                        &endpoint,
                        Some("fixture"),
                    )
                    .await
                    .unwrap();
                    pending.finish(Some(AuthorizedModels {
                        overrides: Default::default(),
                        model_ids: ids.into_iter().collect(),
                        endpoint: Some(ApiInfo {
                            id: String::new(),
                            url: endpoint,
                            adapter: "openai-responses".into(),
                            protocols: None,
                        }),
                    }));
                }
                let snapshot = cache.read(&key).unwrap_or_default();
                Ok(ConnectionCatalogs::from([(
                    key.provider_id.clone(),
                    ConnectionCatalog::Selected {
                        key,
                        snapshot,
                        public_metadata: Some(profile_metadata(profile)),
                        profile: Some(profile),
                    },
                )]))
            })
        })
    };
    let model_id = "catalog-subscription";
    let verify_b = |provider: &Info| {
        assert!(!provider.models.contains_key("only-a"));
        assert_eq!(provider.models["only-b"].api.url, endpoint_b);
        assert_eq!(provider.models["saved-but-unavailable"].status, "unavailable");
        let model = &provider.models["shared"];
        assert_eq!(model.name, "User's alias");
        assert_eq!(model.api.url, endpoint_b);
        assert_eq!(
            model.capabilities.reasoning_options,
            Some(vec![model_reasoning::ReasoningOption::Effort { values: vec!["high".into()] }])
        );
        assert_eq!(model.variants["fast"]["service_tier"], "priority");
        assert!(!serde_json::to_string(provider).unwrap().contains("private-fixture"));
    };
    let read_settings =
        || async { settings_provider_list(false).await.map(|(providers, _)| providers) };
    CONNECTION_CATALOG_BOUNDARY
        .scope(boundary, async {
            let switch = async {
                entered_a.notified().await;
                selected_b.store(true, Ordering::SeqCst);
                let provider = get_provider_for_connection(model_id, "b").await.unwrap().unwrap();
                assert!(provider.models.contains_key("only-b"));
                let providers = read_settings().await.unwrap();
                verify_b(&providers[model_id]);
                assert!(get_model(model_id, "only-a").await.is_err());
                assert!(get_model(model_id, "saved-but-unavailable").await.is_err());
                assert!(get_provider(model_id).await.is_err());
                assert!(get_model_for_connection(model_id, "only-b", "a").await.is_err());
                let authorized = get_model_for_connection(model_id, "shared", "b").await.unwrap();
                assert_eq!(authorized.options["temperature"], 0.1);
                resume_a.notify_one();
            };
            let (late, ()) = tokio::time::timeout(Duration::from_secs(15), async {
                tokio::join!(read_settings(), switch)
            })
            .await
            .expect("both accounts must complete");
            verify_b(&late.unwrap()[model_id]);
        })
        .await;
    server_a.await.unwrap();
    server_b.await.unwrap();
}

#[test]
fn model_connections_catalog_cache_keys_include_user_and_binding_revision() {
    let cache = ConnectionCatalogCache::default();
    let key = binding("shared", "chatgpt-oauth");
    let previous = cache.begin(key.clone()).unwrap();
    let mut other_user = key.clone();
    other_user.scope = other_user.scope.with_user_id(UserId::new("other-user").unwrap());
    let mut relinked = key.clone();
    relinked.binding_revision = "2".into();
    cache.begin(relinked.clone()).unwrap().finish(Some(AuthorizedModels {
        overrides: Default::default(),
        model_ids: ["new".to_owned()].into(),
        endpoint: None,
    }));
    cache.invalidate(&key);
    assert!(!previous.finish(Some(AuthorizedModels {
        overrides: Default::default(),
        model_ids: ["previous".to_owned()].into(),
        endpoint: None,
    })));
    assert!(cache.read(&other_user).is_none());
    assert!(cache.read(&key).is_none());
    assert!(cache.read(&relinked).unwrap().models.unwrap().model_ids.contains("new"));
    cache.begin(relinked.clone()).unwrap().finish(None);
    assert!(cache.read(&relinked).unwrap().models.is_none());
}

#[tokio::test]
async fn model_connections_catalog_concurrent_discovery_observes_completion_or_invalidation() {
    let cache = ConnectionCatalogCache::default();
    let key = binding("shared", "codex-browser");
    let ticket = cache.begin(key.clone()).unwrap();
    let mut reader = Box::pin(cache.read_after_discovery(&key));
    assert!(futures_util::poll!(&mut reader).is_pending());
    ticket.finish(Some(AuthorizedModels::default()));
    assert!(reader.await.unwrap().models.is_some());

    let cancelled = cache.begin(key.clone()).unwrap();
    let mut reader = Box::pin(cache.read_after_discovery(&key));
    assert!(futures_util::poll!(&mut reader).is_pending());
    drop(cancelled);
    assert!(reader.await.unwrap().models.is_none());

    let removed = cache.begin(key.clone()).unwrap();
    let mut reader = Box::pin(cache.read_after_discovery(&key));
    assert!(futures_util::poll!(&mut reader).is_pending());
    cache.invalidate(&key);
    assert!(reader.await.is_none());
    assert!(!removed.finish(Some(AuthorizedModels::default())));
}

#[tokio::test]
async fn catalog_cache_hit_skips_read_connections_reuses_excluded_slot_and_resolves_consistently() {
    use std::sync::atomic::AtomicUsize;

    if run_isolated_in(
        module_path!(),
        "catalog_cache_hit_skips_read_connections_reuses_excluded_slot_and_resolves_consistently",
    )
    .await
    {
        return;
    }
    ensure_host();
    config::update(serde_json::json!({
        "providers": {
            "catalog-cache-direct": {
                "api": "https://direct.example.test/v1",
                "models": {
                    "direct-model": {"status": "active", "name": "Direct Model"}
                }
            },
            "catalog-subscription": {
                "api": "https://bound.example.test/v1",
                "models": {
                    "shared": {"status": "active", "name": "Bound Shared"}
                }
            }
        }
    }))
    .await
    .unwrap();
    invalidate_cache().await;

    let cache = Arc::new(ConnectionCatalogCache::default());
    let key = binding("conn-1", "chatgpt-oauth");
    let ticket = cache.begin(key.clone()).unwrap();
    ticket.finish(Some(AuthorizedModels {
        overrides: Default::default(),
        model_ids: ["shared".to_string()].into_iter().collect(),
        endpoint: Some(ApiInfo {
            id: String::new(),
            url: "https://authorized.example.test/v1".into(),
            adapter: "openai-responses".into(),
            protocols: None,
        }),
    }));

    let read_connections_calls = Arc::new(AtomicUsize::new(0));
    let boundary = {
        let cache = Arc::clone(&cache);
        let key = key.clone();
        let calls = Arc::clone(&read_connections_calls);
        Arc::new(move |_discover: bool, _refresh: bool| -> agent_project::BoxFuture<_> {
            calls.fetch_add(1, Ordering::SeqCst);
            let snapshot = cache.read(&key).unwrap_or_default();
            let key = key.clone();
            Box::pin(async move {
                Ok(ConnectionCatalogs::from([(
                    key.provider_id.clone(),
                    ConnectionCatalog::Selected {
                        key,
                        snapshot,
                        public_metadata: Some(profile_metadata(SubscriptionProfile::ChatGpt)),
                        profile: Some(SubscriptionProfile::ChatGpt),
                    },
                )]))
            })
        })
    };

    CONNECTION_CATALOG_BOUNDARY
        .scope(boundary, async {
            // Cold call populates the Discover slot (once, without entering the discovery loop because grant is already fresh).
            let first = get_model("catalog-cache-direct", "direct-model").await.unwrap();
            let calls_after_discover_cold = read_connections_calls.load(Ordering::SeqCst);
            assert_eq!(calls_after_discover_cold, 1);

            // Warm cache hits on Discover slot must not re-invoke read_connections.
            let second = get_model("catalog-cache-direct", "direct-model").await.unwrap();
            let snapshot = catalog_snapshot().await.unwrap();
            let (exec_provider, exec_model) =
                resolve_model_for_execution("catalog-cache-direct", "direct-model").await.unwrap();
            assert_eq!(
                read_connections_calls.load(Ordering::SeqCst),
                calls_after_discover_cold,
                "warm Discover cache hits must not re-invoke read_connections"
            );
            assert_eq!(first.id, second.id);
            assert_eq!(first.api.url, exec_model.api.url);
            assert_eq!(exec_provider.id, "catalog-cache-direct");
            assert_eq!(
                snapshot.get_model("catalog-cache-direct", "direct-model").unwrap().id,
                "direct-model"
            );

            // Non-local Excluded view populates its own cache slot once, then hits cache without re-invoking read_connections.
            let (excluded_first, _) = settings_provider_list(false).await.unwrap();
            let calls_after_excluded_cold = read_connections_calls.load(Ordering::SeqCst);
            assert_eq!(calls_after_excluded_cold, calls_after_discover_cold + 1);

            let (excluded_second, _) = settings_provider_list(false).await.unwrap();
            assert_eq!(
                read_connections_calls.load(Ordering::SeqCst),
                calls_after_excluded_cold,
                "warm Excluded cache hits must reuse the Excluded slot without re-invoking read_connections"
            );
            assert_eq!(
                excluded_first["catalog-subscription"].models["shared"].api.url,
                "https://authorized.example.test/v1"
            );
            assert_eq!(
                excluded_second["catalog-subscription"].models["shared"].api.url,
                excluded_first["catalog-subscription"].models["shared"].api.url
            );
        })
        .await;
}
