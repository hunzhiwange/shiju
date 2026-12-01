use serde_json::json;

use super::*;

const PROVIDER: &str = "amazon-bedrock";
const KEY: &str = "fixture-bedrock-bearer";

#[test]
fn model_connection_bedrock_key_uses_only_the_bearer_environment_variable() {
    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let store = ConnectionStore::new(database.clone(), home.path()).unwrap();
    let mut registry = Registry {
        context: ConnectionContext {
            tenant: vw_api_transport::TenantScope::default(),
            directory: home.path().to_string_lossy().into_owned(),
            headers: Default::default(),
            database: None,
            browser_on_gateway_host: false,
        },
        database,
        store,
        providers: vec![PROVIDER.into()],
    };
    agent_env::provide_with(
        [
            ("AWS_REGION".into(), "us-west-2".into()),
            ("AWS_ACCESS_KEY_ID".into(), "fixture-aws-access-id".into()),
            ("AWS_SECRET_ACCESS_KEY".into(), "fixture-aws-secret".into()),
            ("AWS_PROFILE".into(), "fixture-profile".into()),
        ]
        .into(),
        || {
            let available = |registry: &Registry| {
                registry.methods().iter().any(|method| {
                    method.provider_id == PROVIDER && method.method_id == environment_key::METHOD_ID
                })
            };
            assert!(!available(&registry));
            agent_env::set("AWS_BEARER_TOKEN_BEDROCK", KEY);
            assert!(available(&registry));
            assert!(!serde_json::to_string(&registry.methods()).unwrap().contains(KEY));

            let owner = registry.owner();
            registry
                .store
                .save_environment(&owner, PROVIDER, environment_key::METHOD_ID, true)
                .unwrap();
            let selected = registry
                .store
                .catalog_connections(&owner)
                .unwrap()
                .remove(PROVIDER)
                .flatten()
                .unwrap();
            let (west_revision, west, _) = environment_key::catalog(&owner, &selected).unwrap();
            assert_eq!(west.url, "https://bedrock-mantle.us-west-2.api.aws/v1");
            agent_env::set("AWS_REGION", "us-east-1");
            assert!(environment_key::relay_key(&owner, &selected, &west_revision).is_err());
            let (east_revision, east, _) = environment_key::catalog(&owner, &selected).unwrap();
            assert_eq!(east.url, "https://bedrock-mantle.us-east-1.api.aws/v1");
            assert_ne!(west_revision, east_revision);

            registry.context.tenant = registry
                .context
                .tenant
                .clone()
                .with_user_id(vw_api_transport::UserId::new("other-user").unwrap());
            assert!(!available(&registry));
        },
    );
}

#[test]
fn model_connection_bedrock_key_manual_target_requires_an_official_region() {
    let catalog =
        provider_model_cache::ModelsSnapshot { providers: Default::default(), fetched_at: None };
    let target = |config| {
        let config = serde_json::from_value(config).unwrap();
        manual_key::target(&config, &catalog, PROVIDER)
    };
    agent_env::provide_with(Default::default(), || {
        let east = target(json!({})).unwrap();
        assert_eq!(east.url, "https://bedrock-mantle.us-east-1.api.aws/v1");
        assert_eq!(east.adapter, "openai-compatible");
        let west =
            target(json!({"providers":{(PROVIDER):{"options":{"region":"us-west-2"}}}})).unwrap();
        assert_eq!(west.url, "https://bedrock-mantle.us-west-2.api.aws/v1");
        for config in [
            json!({"api":"https://example.invalid/v1"}),
            json!({"options":{"region":"us-east-1.example.invalid"}}),
            json!({"options":{"region":"us-west-1"}}),
        ] {
            assert!(target(json!({"providers":{(PROVIDER):config}})).is_err());
        }
    });
}

#[tokio::test]
async fn model_connection_bedrock_key_gateway_uses_selected_connection_and_region() {
    use axum::{
        Extension, Json, Router,
        http::HeaderMap,
        routing::{get, post},
    };
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity,
        provider_transport::{ProviderTransport, with_loopback_bedrock_key},
    };
    use serde_json::Value;
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;
    use vw_api_transport::TenantScope;

    const CHILD: &str = "SHIJU_BEDROCK_KEY_TEST_CHILD";
    const TEST: &str = "model_connection_bedrock_key_gateway_uses_selected_connection_and_region";
    const ENV_KEY: &str = "fixture-bedrock-environment";
    const SHARED: &str = "openai.gpt-oss-120b";
    const EAST_ONLY: &str = "openai.gpt-oss-20b";
    const EAST: &str = "https://bedrock-mantle.us-east-1.api.aws/v1";
    const WEST: &str = "https://bedrock-mantle.us-west-2.api.aws/v1";

    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{module}::{TEST}"), "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env("AWS_BEARER_TOKEN_BEDROCK", ENV_KEY)
                .env("AWS_REGION", "us-east-1")
                .env("AWS_PROFILE", "fixture-profile")
                .env(CHILD, "1")
                .current_dir(root.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated gateway test timed out")
        .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let tenant = TenantScope::default();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers": {(PROVIDER): {"options": {"region": "us-west-2"}}}}),
    )
    .await
    .unwrap();
    let router = crate::gateway::api::handlers::provider::router().layer(Extension(tenant.clone()));
    let (gateway, _gateway) = serve_bedrock_fixture(router).await;
    let gateway = format!("http://{gateway}");
    let client =
        reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(15)).build().unwrap();
    let methods: Vec<ProviderConnectionMethod> = client
        .get(format!("{gateway}/provider/connection-methods"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    for method in [API_KEY_METHOD_ID, environment_key::METHOD_ID] {
        assert!(
            methods.iter().any(|entry| entry.provider_id == PROVIDER && entry.method_id == method)
        );
    }

    let directory = std::env::current_dir().unwrap().to_string_lossy().into_owned();
    let registry = chatgpt::open_registry(&tenant, &directory).unwrap();
    // Keep an independent Profile record in the store while the same provider runs via Bearer.
    let profile = registry
        .store
        .save_bedrock_profile(
            &registry.owner(),
            Some("fixture-profile".into()),
            "us-west-2".into(),
            "fixture-principal".into(),
            false,
        )
        .unwrap();
    client
        .post(format!("{gateway}/provider/connections/{}/select", profile.connection_id))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    let mut previous = None;
    for (method, input, key, base) in [
        (API_KEY_METHOD_ID, json!({"key":KEY}), KEY, WEST),
        (environment_key::METHOD_ID, json!({}), ENV_KEY, EAST),
    ] {
        let result = client
            .post(format!("{gateway}/provider/connections"))
            .json(&json!({"provider_id":PROVIDER, "method_id":method, "input":input}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(!result.contains(key));
        let ProviderConnectResult::Connected { connection } =
            serde_json::from_str(&result).unwrap()
        else {
            panic!("expected a saved Bedrock connection");
        };
        let id = connection.connection_id;
        assert_ne!(id, profile.connection_id);
        client
            .post(format!("{gateway}/provider/connections/{id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
        let models = send.clone();
        let router = Router::new()
            .route("/v1/models", get(move |headers: HeaderMap| {
                let models = models.clone();
                async move {
                    models.send(("/v1/models", headers, Value::Null)).unwrap();
                    let mut ids = vec![json!({"id": SHARED}), json!({"id":"anthropic.claude-sonnet-5"})];
                    if base == EAST {
                        ids.push(json!({"id": EAST_ONLY}));
                    }
                    Json(json!({"data": ids}))
                }
            }))
            .route("/v1/chat/completions", post(move |headers: HeaderMap, Json(body): Json<Value>| {
                let send = send.clone();
                async move {
                    send.send(("/v1/chat/completions", headers, body)).unwrap();
                    ([("content-type", "text/event-stream")], concat!(
                        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"openai.gpt-oss-120b\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"verified\"},\"finish_reason\":null}]}\n\n",
                        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"openai.gpt-oss-120b\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                        "data: [DONE]\n\n",
                    ))
                }
            }));
        let (address, _upstream) = serve_bedrock_fixture(router).await;
        let scope = tenant.clone();
        let profile_id = profile.connection_id.clone();
        let prior = previous.take();
        previous = Some(crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(with_loopback_bedrock_key(base, address, async move {
                    use crate::provider::provider;
                    let providers = provider::list().await.unwrap();
                    let models = &providers[PROVIDER].models;
                    assert_eq!(models.contains_key(EAST_ONLY), base == EAST);
                    assert!(!models.contains_key("anthropic.claude-sonnet-5"));
                    assert!(provider::get_model_for_connection(PROVIDER, SHARED, &profile_id).await.is_err());
                    let model = provider::get_model_for_connection(PROVIDER, SHARED, &id).await.unwrap();
                    assert_eq!(model.api.url, base);
                    assert!(model.capabilities.toolcall);
                    let connection = model.connection().unwrap();
                    let binding = ConnectionRelayIdentity {
                        relay: RelayIdentity {
                            tenant: scope,
                            project: agent_project::instance::project().unwrap().id,
                            session: "ses_bedrock:ordinary".into(),
                            provider: PROVIDER.into(),
                            model: SHARED.into(),
                            generation: 0,
                        },
                        connection_id: connection.id.clone(),
                        revision: connection.revision.clone(),
                    };
                    let directory = agent_project::instance::directory();
                    if let Some(prior) = prior {
                        assert!(matches!(relay::credential(&prior, directory.clone()).await, Err(StatusCode::CONFLICT)));
                    }
                    let credential = relay::credential(&binding, directory).await.unwrap();
                    let transport = ProviderTransport::with_test_client(
                        reqwest::Client::builder().no_proxy().build().unwrap()
                    );
                    let execute = |model: model_types::Model| {
                        let transport = &transport;
                        let binding = &binding;
                        let credential = &credential;
                        async move {
                            transport.execute_bound(
                                binding, &model, credential, "/v1/chat/completions",
                                &serde_json::to_vec(&json!({
                                    "model": SHARED, "messages": [{"role":"user","content":"hello"}],
                                    "stream": true
                                })).unwrap(),
                                CancellationToken::new(),
                            ).await
                        }
                    };
                    let mut wrong_region = model.clone();
                    wrong_region.api.url = if base == EAST { WEST } else { EAST }.into();
                    assert!(matches!(execute(wrong_region).await, Err(StatusCode::FORBIDDEN)));
                    let response = execute(model).await.unwrap();
                    let output = axum::body::to_bytes(response.into_body(), 32 * 1024).await.unwrap();
                    assert!(String::from_utf8_lossy(&output).contains("verified"));
                    binding
                }))
            }),
        ).await.unwrap());

        for expected in ["/v1/models", "/v1/chat/completions"] {
            let (path, headers, body) = requests.try_recv().unwrap();
            assert_eq!(path, expected);
            assert_eq!(headers["authorization"], format!("Bearer {key}"));
            assert!(!headers.contains_key("x-amz-date"));
            if !body.is_null() {
                assert_eq!(body["model"], SHARED);
            }
        }
        assert!(requests.try_recv().is_err());
    }
}

async fn serve_bedrock_fixture(
    router: axum::Router,
) -> (std::net::SocketAddr, tokio_util::task::AbortOnDropHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (address, tokio_util::task::AbortOnDropHandle::new(task))
}
