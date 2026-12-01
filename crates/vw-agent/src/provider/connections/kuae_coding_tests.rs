use serde_json::json;

const PROVIDER: &str = "kuae-cloud-coding-plan";
const BASE: &str = "https://coding-plan-endpoint.kuaecloud.net/v1";
const MODEL: &str = "GLM-4.7";
const ENVIRONMENT: &str = "KUAE_API_KEY";
const UNTRUSTED: &str = "https://example.invalid/v1";

fn catalog() -> provider_model_cache::ModelsSnapshot {
    let mut providers = provider_model_cache::bundled_models("kuae_coding");
    providers.retain(|id, _| id == PROVIDER);
    assert_eq!(providers[PROVIDER].env, [ENVIRONMENT]);
    assert!(providers[PROVIDER].models.contains_key(MODEL));
    provider_model_cache::ModelsSnapshot { providers, fetched_at: None }
}

#[test]
fn model_connection_kuae_coding_pins_catalog_deployment() {
    let config = serde_json::from_value(json!({"providers": {
        (PROVIDER): {"api": UNTRUSTED, "adapter": "openai-responses"}
    }}))
    .unwrap();
    let mut catalog = catalog();
    let target = super::manual_key::target(&config, &catalog, PROVIDER).unwrap();
    assert_eq!(target.url, BASE);
    assert_eq!(target.adapter, "openai-compatible");

    catalog.providers.get_mut(PROVIDER).unwrap().api = Some(UNTRUSTED.into());
    assert!(super::manual_key::target(&config, &catalog, PROVIDER).is_err());
}

#[tokio::test]
async fn model_connection_kuae_coding_gateway() {
    use axum::{
        Extension, Json, Router,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::post,
    };
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity,
        provider_transport::{ProviderTransport, with_loopback_kuae_coding},
    };
    use model_types::{ProviderConnectResult, ProviderConnectionMethod};
    use serde_json::Value;
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;
    use vw_api_transport::TenantScope;

    const TEST: &str = "model_connection_kuae_coding_gateway";
    const CHILD: &str = "SHIJU_KUAE_CODING_TEST_CHILD";
    const MANUAL_KEY: &str = "fixture-kuae-manual";
    const ENV_KEY: &str = "fixture-kuae-environment";
    const CHAT: &str = "/v1/chat/completions";
    const STREAM: &str = concat!(
        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"GLM-4.7\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"verified\"},\"finish_reason\":null}]}\n\n",
        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"GLM-4.7\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
        "data: [DONE]\n\n",
    );

    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("models.json");
        std::fs::write(&path, serde_json::to_vec(&catalog().providers).unwrap()).unwrap();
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
                .env("VIBEWINDOW_MODELS_PATH", path)
                .env(ENVIRONMENT, ENV_KEY)
                .env(CHILD, "1")
                .current_dir(root.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated gateway test timed out")
        .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        return;
    }

    let tenant = TenantScope::default();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers": {(PROVIDER): {"api": "http://127.0.0.1:1/v1"}}}),
    )
    .await
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway = format!("http://{}", listener.local_addr().unwrap());
    let router = crate::gateway::api::handlers::provider::router().layer(Extension(tenant.clone()));
    let _gateway = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    }));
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

    let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let upstream = Router::new().route(
        CHAT,
        post(move |headers: HeaderMap, Json(body): Json<Value>| {
            let send = send.clone();
            async move {
                let rejected = headers["authorization"] == format!("Bearer {ENV_KEY}");
                send.send((headers, body)).unwrap();
                if rejected {
                    (
                        StatusCode::UNAUTHORIZED,
                        Json(json!({"error":{"code":"AuthenticationError","type":"Unauthorized"}})),
                    )
                        .into_response()
                } else {
                    ([("content-type", "text/event-stream")], STREAM).into_response()
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let _upstream = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    }));
    let mut previous_id = None;
    for (method, input, key) in [
        ("api-key", json!({"key": MANUAL_KEY}), MANUAL_KEY),
        ("environment-key", json!({}), ENV_KEY),
    ] {
        assert!(methods.iter().any(|row| row.provider_id == PROVIDER && row.method_id == method));
        let saved = client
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
        assert!(!saved.contains(key));
        let ProviderConnectResult::Connected { connection } = serde_json::from_str(&saved).unwrap()
        else {
            panic!("expected a saved KUAE connection");
        };
        let id = connection.connection_id;
        assert_ne!(previous_id.as_ref(), Some(&id));
        previous_id = Some(id.clone());
        client
            .post(format!("{gateway}/provider/connections/{id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let scope = tenant.clone();
        crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(async move {
                    use crate::provider::provider;

                    provider::list().await.unwrap();
                    let model =
                        provider::get_model_for_connection(PROVIDER, MODEL, &id).await.unwrap();
                    assert_eq!(model.api.url, BASE);
                    assert_eq!(model.api.adapter, "openai-compatible");
                    let connection = model.connection().unwrap();
                    assert_eq!(connection.id, id);
                    let binding = ConnectionRelayIdentity {
                        relay: RelayIdentity {
                            tenant: scope,
                            project: agent_project::instance::project().unwrap().id,
                            session: "ses_kuae:ordinary".into(),
                            provider: PROVIDER.into(),
                            model: model.id.clone(),
                            generation: 0,
                        },
                        connection_id: id,
                        revision: connection.revision.clone(),
                    };
                    let credential =
                        super::relay::credential(&binding, agent_project::instance::directory())
                            .await
                            .unwrap();
                    let guarded = reqwest::Client::builder()
                        .redirect(reqwest::redirect::Policy::none())
                        .proxy(reqwest::Proxy::custom(move |url| {
                            (url.host_str() != Some("127.0.0.1"))
                                .then(|| format!("http://{address}"))
                        }))
                        .build()
                        .unwrap();
                    let transport = ProviderTransport::with_test_client(guarded);
                    let body = serde_json::to_vec(&json!({
                        "model":MODEL, "messages":[{"role":"user","content":"hello"}],
                        "max_tokens":10, "stream":true
                    }))
                    .unwrap();
                    let execute = |model: model_types::Model| {
                        let (transport, binding, credential, body) =
                            (&transport, &binding, &credential, &body);
                        async move {
                            transport
                                .execute_bound(
                                    binding,
                                    &model,
                                    credential,
                                    "/v1/messages",
                                    body,
                                    CancellationToken::new(),
                                )
                                .await
                        }
                    };
                    let response = with_loopback_kuae_coding(address, execute(model.clone())).await;
                    if key == MANUAL_KEY {
                        let stream = axum::body::to_bytes(response.unwrap().into_body(), 8192)
                            .await
                            .unwrap();
                        assert!(String::from_utf8_lossy(&stream).contains("verified"));
                    } else {
                        assert_eq!(response.unwrap_err(), StatusCode::UNAUTHORIZED);
                    }

                    let mut wrong_model = model;
                    wrong_model.api.url = UNTRUSTED.into();
                    wrong_model.api.protocols = None;
                    assert_eq!(execute(wrong_model).await.unwrap_err(), StatusCode::FORBIDDEN);
                })
            }),
        )
        .await
        .unwrap();

        let (headers, body) = requests.try_recv().unwrap();
        assert_eq!(headers["authorization"], format!("Bearer {key}"));
        assert!(!headers.contains_key("x-api-key"));
        assert_eq!(body["model"], MODEL);
        assert_eq!(body["stream"], true);
        assert!(requests.try_recv().is_err());
    }
}
