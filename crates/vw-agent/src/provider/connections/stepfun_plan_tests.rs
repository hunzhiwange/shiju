use super::*;
use serde_json::json;
use vw_api_transport::TenantScope;

const CHINA: &str = "stepfun-step-plan";
const GLOBAL: &str = "stepfun-ai-step-plan";
const CHINA_BASE: &str = "https://api.stepfun.com/step_plan/v1";
const GLOBAL_BASE: &str = "https://api.stepfun.ai/step_plan/v1";
const CHINA_KEY: &str = "fixture-stepfun-plan-cn";
const GLOBAL_KEY: &str = "fixture-stepfun-plan-global";

#[test]
fn model_connection_stepfun_plan_pins_regional_targets() {
    let mut config = crate::config::Config::default();
    config.providers.insert(CHINA.into(), json!({"api": "https://api.stepfun.com/v1"}));
    config.providers.insert(GLOBAL.into(), json!({"api": CHINA_BASE}));
    let providers = provider_model_cache::bundled_models("stepfun_plan");
    let catalog = provider_model_cache::ModelsSnapshot { providers, fetched_at: None };
    for (provider, expected) in [
        (CHINA, CHINA_BASE),
        (GLOBAL, GLOBAL_BASE),
        ("stepfun", "https://api.stepfun.com/v1"),
        ("stepfun-ai", "https://api.stepfun.ai/v1"),
    ] {
        let target = manual_key::target(&config, &catalog, provider).unwrap();
        assert_eq!(target.url, expected, "{provider}");
        assert_eq!(target.adapter, "openai-compatible");
    }
}

#[test]
fn model_connection_stepfun_plan_requires_scoped_environment_keys() {
    let tenant = TenantScope::default();
    let owner = ConnectionOwner { tenant: &tenant, host: LOCAL_HOST_ID, directory: "" };
    agent_env::provide_with(
        [("STEPFUN_API_KEY".into(), "fixture-stepfun-standard".into())].into(),
        || {
            assert!(environment_key::key(&owner, CHINA).is_err());
            assert!(environment_key::key(&owner, GLOBAL).is_err());
            agent_env::set("STEPFUN_STEP_PLAN_CN_API_KEY", CHINA_KEY);
            assert_eq!(environment_key::key(&owner, CHINA).unwrap(), CHINA_KEY);
            assert!(environment_key::key(&owner, GLOBAL).is_err());
            agent_env::set("STEPFUN_STEP_PLAN_API_KEY", GLOBAL_KEY);
            assert_eq!(environment_key::key(&owner, GLOBAL).unwrap(), GLOBAL_KEY);
            assert_eq!(
                environment_key::key(&owner, "stepfun").unwrap(),
                "fixture-stepfun-standard"
            );
        },
    );
}

#[tokio::test]
async fn model_connection_stepfun_plan_relays_each_selected_deployment() {
    use axum::{
        Extension, Json, Router,
        extract::OriginalUri,
        http::HeaderMap,
        response::IntoResponse,
        routing::{get, post},
    };
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity,
        provider_transport::{ProviderTransport, with_loopback_stepfun},
    };
    use serde_json::Value;
    use std::time::Duration;
    use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};

    const CHILD: &str = "SHIJU_STEPFUN_PLAN_TEST_CHILD";
    const TEST: &str = "model_connection_stepfun_plan_relays_each_selected_deployment";
    const MODEL: &str = "step-3.5-flash";
    const STANDARD_KEY: &str = "fixture-stepfun-standard";
    const STANDARD_BASE: &str = "https://api.stepfun.com/v1";
    const STREAM: &str = concat!(
        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"model\":\"step-3.5-flash\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"stepfun fixture\"},\"finish_reason\":null}]}\n\n",
        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"model\":\"step-3.5-flash\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
        "data: [DONE]\n\n",
    );

    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let catalog = root.path().join("models.json");
        let mut providers = provider_model_cache::bundled_models("stepfun_plan");
        providers.retain(|id, _| matches!(id.as_str(), CHINA | GLOBAL | "stepfun"));
        std::fs::write(&catalog, serde_json::to_vec(&providers).unwrap()).unwrap();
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
                .env("VIBEWINDOW_MODELS_PATH", catalog)
                .env("STEPFUN_STEP_PLAN_API_KEY", GLOBAL_KEY)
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
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway = format!("http://{}", listener.local_addr().unwrap());
    let app = crate::gateway::api::handlers::provider::router().layer(Extension(tenant.clone()));
    let _gateway = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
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
    for provider in [CHINA, GLOBAL, "stepfun"] {
        assert!(methods.iter().any(|method| {
            method.provider_id == provider && method.method_id == API_KEY_METHOD_ID
        }));
    }
    assert!(methods.iter().any(|method| {
        method.provider_id == GLOBAL && method.method_id == environment_key::METHOD_ID
    }));
    assert!(!methods.iter().any(|method| {
        method.provider_id == CHINA && method.method_id == environment_key::METHOD_ID
    }));

    let mut connection_ids = Vec::new();
    for (provider, base, key, method, input) in [
        (CHINA, CHINA_BASE, CHINA_KEY, API_KEY_METHOD_ID, json!({"key": CHINA_KEY})),
        ("stepfun", STANDARD_BASE, STANDARD_KEY, API_KEY_METHOD_ID, json!({"key": STANDARD_KEY})),
        (GLOBAL, GLOBAL_BASE, GLOBAL_KEY, environment_key::METHOD_ID, json!({})),
    ] {
        let saved = client
            .post(format!("{gateway}/provider/connections"))
            .json(&json!({"provider_id": provider, "method_id": method, "input": input}))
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
            panic!("expected a saved connection");
        };
        let id = connection.connection_id;
        let directory = std::env::current_dir().unwrap();
        client
            .post(format!("{gateway}/provider/connections/{id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
        let catalog_send = send.clone();
        let prefix = if provider == "stepfun" { "/v1" } else { "/step_plan/v1" };
        let app = Router::new()
            .route(
                &format!("{prefix}/models"),
                get(move |headers: HeaderMap| async move {
                    catalog_send.send((headers["authorization"].clone(), None)).unwrap();
                    Json(json!({"data": [{"id": MODEL}]}))
                }),
            )
            .route(
                &format!("{prefix}/chat/completions"),
                post(move |uri: OriginalUri, headers: HeaderMap, Json(body): Json<Value>| {
                    let send = send.clone();
                    async move {
                        assert_eq!(uri.path(), format!("{prefix}/chat/completions"));
                        assert_eq!(body["model"], MODEL);
                        let limit = body["max_tokens"].as_u64().unwrap();
                        send.send((headers["authorization"].clone(), Some(limit))).unwrap();
                        match limit {
                            11 => (StatusCode::TOO_MANY_REQUESTS, "fixture quota").into_response(),
                            12 => {
                                (StatusCode::NOT_FOUND, "fixture model unavailable").into_response()
                            }
                            _ => ([("content-type", "text/event-stream")], STREAM).into_response(),
                        }
                    }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let _upstream = AbortOnDropHandle::new(tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        }));

        let scope = tenant.clone();
        let selected_id = id.clone();
        with_loopback_stepfun(
            base,
            address,
            crate::session::ui_store::with_tenant_scope(
                tenant.clone(),
                agent_project::instance::provide(directory, None, move || {
                    Box::pin(async move {
                        use crate::provider::provider::get_model_for_connection;
                        let model =
                            get_model_for_connection(provider, MODEL, &selected_id).await.unwrap();
                        assert!(
                            get_model_for_connection(provider, "unknown-model", &selected_id)
                                .await
                                .is_err()
                        );
                        assert_eq!(model.api.url, base);
                        let connection = model.connection().unwrap();
                        let binding = ConnectionRelayIdentity {
                            relay: RelayIdentity {
                                tenant: scope,
                                project: agent_project::instance::project().unwrap().id,
                                session: "ses_stepfun:ordinary".into(),
                                provider: provider.into(),
                                model: model.id.clone(),
                                generation: 0,
                            },
                            connection_id: connection.id.clone(),
                            revision: connection.revision.clone(),
                        };
                        let credential = super::relay::credential(
                            &binding,
                            agent_project::instance::directory(),
                        )
                        .await
                        .unwrap();
                        let transport = ProviderTransport::new().unwrap();
                        let execute = |model: model_types::Model, limit| {
                            let transport = &transport;
                            let binding = &binding;
                            let credential = &credential;
                            async move {
                                let body = json!({
                                    "model": MODEL, "messages": [{"role": "user", "content": "hi"}],
                                    "stream": true, "max_tokens": limit
                                });
                                transport
                                    .execute_bound(
                                        binding,
                                        &model,
                                        credential,
                                        "/v1/chat/completions",
                                        &serde_json::to_vec(&body).unwrap(),
                                        CancellationToken::new(),
                                    )
                                    .await
                            }
                        };
                        let response = execute(model.clone(), 10).await.unwrap();
                        assert_eq!(
                            axum::body::to_bytes(response.into_body(), 4096).await.unwrap(),
                            STREAM
                        );
                        if provider != "stepfun" {
                            assert_eq!(
                                execute(model.clone(), 11).await.unwrap_err(),
                                StatusCode::TOO_MANY_REQUESTS
                            );
                            assert_eq!(
                                execute(model.clone(), 12).await.unwrap_err(),
                                StatusCode::NOT_FOUND
                            );
                            let still_selected =
                                get_model_for_connection(provider, MODEL, &selected_id)
                                    .await
                                    .unwrap();
                            let still_selected = still_selected.connection().unwrap();
                            assert_eq!(still_selected.id, connection.id);
                            assert_eq!(still_selected.revision, connection.revision);
                            if provider == CHINA {
                                let mut wrong_endpoint = model;
                                wrong_endpoint.api.url = STANDARD_BASE.into();
                                assert_eq!(
                                    execute(wrong_endpoint, 10).await.unwrap_err(),
                                    StatusCode::FORBIDDEN
                                );
                            }
                        }
                    })
                }),
            ),
        )
        .await
        .unwrap();
        let requests: Vec<_> = std::iter::from_fn(|| requests.try_recv().ok()).collect();
        let expected = if provider == "stepfun" {
            vec![None, Some(10)]
        } else {
            vec![Some(10), Some(11), Some(12)]
        };
        assert_eq!(requests.iter().map(|(_, limit)| *limit).collect::<Vec<_>>(), expected);
        for (auth, _) in requests {
            assert_eq!(auth, format!("Bearer {key}").as_str());
        }
        assert!(!connection_ids.contains(&id));
        connection_ids.push(id);
    }
}
