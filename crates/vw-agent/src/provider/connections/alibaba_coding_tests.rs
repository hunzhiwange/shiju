use super::manual_key;
use provider_model_cache::{ModelsSnapshot, bundled_models};
use serde_json::json;

const GLOBAL: &str = "alibaba-coding-plan";
const CHINA: &str = "alibaba-coding-plan-cn";
const GLOBAL_BASE: &str = "https://coding-intl.dashscope.aliyuncs.com/v1";
const CHINA_BASE: &str = "https://coding.dashscope.aliyuncs.com/v1";
const MODEL: &str = "qwen3.7-plus";

#[test]
fn model_connection_alibaba_coding_pins_the_selected_region() {
    let config = serde_json::from_value(json!({"providers": {
        (GLOBAL): {"api": "https://dashscope-intl.aliyuncs.com/compatible-mode/v1"},
        (CHINA): {"api": "https://token-plan.cn-beijing.maas.aliyuncs.com/compatible-mode/v1"}
    }}))
    .unwrap();
    let mut catalog =
        ModelsSnapshot { providers: bundled_models("alibaba_coding"), fetched_at: None };
    for (provider, expected) in [
        (GLOBAL, GLOBAL_BASE),
        (CHINA, CHINA_BASE),
        ("alibaba", "https://dashscope-intl.aliyuncs.com/compatible-mode/v1"),
        ("alibaba-cn", "https://dashscope.aliyuncs.com/compatible-mode/v1"),
        (
            "alibaba-token-plan",
            "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1",
        ),
        (
            "alibaba-token-plan-cn",
            "https://token-plan.cn-beijing.maas.aliyuncs.com/compatible-mode/v1",
        ),
    ] {
        assert!(catalog.providers[provider].models.contains_key(MODEL));
        let endpoint = manual_key::target(&config, &catalog, provider).unwrap();
        assert_eq!(endpoint.url, expected, "{provider}");
        assert_eq!(endpoint.adapter, "openai-compatible");
    }
    catalog.providers.get_mut(CHINA).unwrap().api = Some(GLOBAL_BASE.into());
    assert!(manual_key::target(&config, &catalog, CHINA).is_err());
}

const TEST: &str = "model_connection_alibaba_coding_gateway";
const CHILD: &str = "SHIJU_ALIBABA_CODING_TEST_CHILD";
const GLOBAL_KEY: &str = "sk-sp-fixture-global";
const CHINA_KEY: &str = "sk-sp-fixture-china";
const STREAM: &str = concat!(
    "data: {\"id\":\"chatcmpl-fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"qwen3.7-plus\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"tool_calls\":[{\"index\":0,\"id\":\"call_fixture\",\"type\":\"function\",\"function\":{\"name\":\"lookup\",\"arguments\":\"{}\"}}]},\"finish_reason\":null}]}\n\n",
    "data: {\"id\":\"chatcmpl-fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"qwen3.7-plus\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
    "data: {\"id\":\"chatcmpl-fixture\",\"object\":\"chat.completion.chunk\",\"model\":\"qwen3.7-plus\",\"choices\":[],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":3,\"total_tokens\":8}}\n\n",
    "data: [DONE]\n\n",
);

#[tokio::test]
async fn model_connection_alibaba_coding_gateway() {
    use axum::{
        Extension, Json, Router,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::post,
    };
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity, provider_transport::ProviderTransport,
    };
    use model_types::{Model, ProviderConnectResult, ProviderConnectionMethod};
    use serde_json::Value;
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;
    use vw_api_transport::TenantScope;

    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let catalog = root.path().join("models.json");
        let mut providers = bundled_models("alibaba_coding");
        providers.retain(|id, _| {
            matches!(id.as_str(), GLOBAL | CHINA | "alibaba" | "alibaba-token-plan-cn")
        });
        for provider in providers.values_mut() {
            provider.models.retain(|id, _| id == MODEL);
        }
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
                .env("ALIBABA_CODING_PLAN_API_KEY", CHINA_KEY)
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
    assert!(
        methods.iter().any(|method| method.provider_id == GLOBAL && method.method_id == "api-key")
    );
    assert!(
        methods
            .iter()
            .any(|method| method.provider_id == CHINA && method.method_id == "environment-key")
    );

    let connect = |provider, method, input| {
        client.post(format!("{gateway}/provider/connections")).json(&json!({
            "provider_id": provider, "method_id": method, "input": input
        }))
    };
    for (provider, key) in [(GLOBAL, "sk-ordinary-fixture"), ("alibaba", GLOBAL_KEY)] {
        assert_eq!(
            connect(provider, "api-key", json!({"key":key})).send().await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }

    let mut ids = Vec::new();
    for (provider, base, method, input, key) in [
        (GLOBAL, GLOBAL_BASE, "api-key", json!({"key":GLOBAL_KEY}), GLOBAL_KEY),
        (CHINA, CHINA_BASE, "environment-key", json!({}), CHINA_KEY),
    ] {
        let saved = connect(provider, method, input)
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
        ids.push(id.clone());
        client
            .post(format!("{gateway}/provider/connections/{id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
        let app = Router::new().route(
            "/v1/chat/completions",
            post(move |headers: HeaderMap, Json(body): Json<Value>| {
                let send = send.clone();
                async move {
                    let limited = body["max_tokens"] == 11;
                    send.send((headers, body)).unwrap();
                    if limited {
                        (StatusCode::TOO_MANY_REQUESTS, "usage allocated quota exceeded")
                            .into_response()
                    } else {
                        ([("content-type", "text/event-stream")], STREAM).into_response()
                    }
                }
            }),
        );
        let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = upstream.local_addr().unwrap();
        let _upstream = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
            axum::serve(upstream, app).await.unwrap();
        }));

        let scope = tenant.clone();
        crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(async move {
                    use crate::provider::provider;
                    let _ = provider::list().await.unwrap();
                    for other in ["alibaba", "alibaba-token-plan-cn"] {
                        assert!(provider::get_model_for_connection(other, MODEL, &id).await.is_err());
                    }
                    assert!(
                        provider::get_model_for_connection(provider, "fixture-unlisted", &id)
                            .await
                            .is_err()
                    );
                    let model = provider::get_model_for_connection(provider, MODEL, &id).await.unwrap();
                    assert_eq!(model.api.url, base);
                    assert_eq!(model.api.adapter, "openai-compatible");
                    let connection = model.connection().unwrap();
                    let binding = ConnectionRelayIdentity {
                        relay: RelayIdentity {
                            tenant: scope,
                            project: agent_project::instance::project().unwrap().id,
                            session: "ses_alibaba:ordinary".into(),
                            provider: provider.into(),
                            model: model.id.clone(),
                            generation: 0,
                        },
                        connection_id: connection.id.clone(),
                        revision: connection.revision.clone(),
                    };
                    let credential = super::relay::credential(&binding, agent_project::instance::directory())
                        .await.unwrap();
                    let transport = ProviderTransport::new().unwrap();
                    let execute = |model: Model, max_tokens| {
                        let transport = &transport;
                        let binding = &binding;
                        let credential = &credential;
                        async move {
                            let body = json!({
                                "model": MODEL, "messages":[{"role":"user","content":"hello"}],
                                "max_tokens": max_tokens, "stream": true,
                                "tools":[{"name":"lookup","input_schema":{"type":"object"}}]
                            });
                            transport.execute_bound(
                                binding, &model, credential, "/v1/messages",
                                &serde_json::to_vec(&body).unwrap(), CancellationToken::new(),
                            ).await
                        }
                    };
                    model_transport::provider_transport::with_loopback_alibaba_coding(address, async {
                        let response = execute(model.clone(), 10).await.unwrap();
                        let stream = axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
                        let stream = std::str::from_utf8(&stream).unwrap();
                        assert!(stream.contains("tool_use") && stream.contains("lookup"), "{stream}");
                        assert_eq!(execute(model.clone(), 11).await.unwrap_err(), StatusCode::TOO_MANY_REQUESTS);
                        for wrong_base in [
                            if base == GLOBAL_BASE { CHINA_BASE } else { GLOBAL_BASE },
                            "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
                            "https://token-plan.cn-beijing.maas.aliyuncs.com/compatible-mode/v1",
                        ] {
                            let mut wrong_model = model.clone();
                            wrong_model.api.url = wrong_base.into();
                            wrong_model.api.protocols = None;
                            assert_eq!(execute(wrong_model, 10).await.unwrap_err(), StatusCode::FORBIDDEN);
                        }
                    }).await;
                })
            }),
        ).await.unwrap();

        for max_tokens in [10, 11] {
            let (headers, body) = requests.try_recv().unwrap();
            assert_eq!(headers["authorization"], format!("Bearer {key}"));
            assert!(!headers.contains_key("x-api-key"));
            assert_eq!(body["model"], MODEL);
            assert_eq!(body["max_tokens"], max_tokens);
            assert_eq!(body.pointer("/tools/0/function/name"), Some(&json!("lookup")));
        }
        assert!(requests.try_recv().is_err());
    }
    assert_ne!(ids[0], ids[1]);
}
