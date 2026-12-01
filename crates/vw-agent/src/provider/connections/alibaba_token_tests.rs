use super::manual_key;
use provider_model_cache::{ModelsSnapshot, bundled_models};
use serde_json::json;

const INTERNATIONAL: &str = "alibaba-token-plan";
const CHINA: &str = "alibaba-token-plan-cn";
const INTERNATIONAL_BASE: &str =
    "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1";
const CHINA_BASE: &str = "https://token-plan.cn-beijing.maas.aliyuncs.com/compatible-mode/v1";

#[test]
fn model_connection_alibaba_token_pins_the_selected_region() {
    let config = serde_json::from_value(json!({"providers": {
        (INTERNATIONAL): {"api": CHINA_BASE},
        (CHINA): {"api": "https://coding.dashscope.aliyuncs.com/v1"}
    }}))
    .unwrap();
    let mut catalog =
        ModelsSnapshot { providers: bundled_models("alibaba_token"), fetched_at: None };
    for (provider, expected) in [(INTERNATIONAL, INTERNATIONAL_BASE), (CHINA, CHINA_BASE)] {
        let endpoint = manual_key::target(&config, &catalog, provider).unwrap();
        assert_eq!(endpoint.url, expected, "{provider}");
        assert_eq!(endpoint.adapter, "openai-compatible");
    }
    catalog.providers.get_mut(CHINA).unwrap().api = Some(INTERNATIONAL_BASE.into());
    assert!(manual_key::target(&config, &catalog, CHINA).is_err());
}

const CHILD: &str = "SHIJU_ALIBABA_TOKEN_TEST_CHILD";
const PERSONAL_KEY: &str = "sk-sp-fixture-personal";
const TEAM_KEY: &str = "sk-sp-fixture-team";
const MODEL: &str = "qwen3.7-plus";
const ADDITIONAL_MODEL: &str = "qwen4-max";
const UNLISTED_MODEL: &str = "other-plan-only";

#[tokio::test]
async fn model_connection_alibaba_token_gateway() {
    use axum::{
        Json, Router,
        body::to_bytes,
        extract::Extension,
        http::{HeaderMap, StatusCode, header::AUTHORIZATION},
        response::IntoResponse,
        routing::get,
    };
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity,
        provider_transport::{ProviderTransport, with_loopback_alibaba_token},
    };
    use model_types::{Model, ProviderConnectResult, ProviderConnectionMethod};
    use serde_json::Value;
    use std::time::Duration;
    use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};
    use vw_api_transport::TenantScope;

    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let catalog = root.path().join("models.json");
        let mut providers = bundled_models("alibaba_token");
        providers.retain(|id, _| {
            matches!(id.as_str(), INTERNATIONAL | CHINA | "alibaba" | "alibaba-coding-plan")
        });
        for provider in providers.values_mut() {
            assert!(provider.models.contains_key(MODEL));
            provider.models.retain(|id, _| matches!(id.as_str(), MODEL | ADDITIONAL_MODEL));
        }
        std::fs::write(&catalog, serde_json::to_vec(&providers).unwrap()).unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    &format!("{module}::model_connection_alibaba_token_gateway"),
                    "--nocapture",
                ])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env("VIBEWINDOW_MODELS_PATH", catalog)
                .env("ALIBABA_TOKEN_PLAN_API_KEY", TEAM_KEY)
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
    let _gateway = AbortOnDropHandle::new(tokio::spawn(async move {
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
    for provider in [INTERNATIONAL, CHINA, "alibaba", "alibaba-coding-plan"] {
        assert!(
            methods
                .iter()
                .any(|method| method.provider_id == provider && method.method_id == "api-key")
        );
    }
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
    assert_eq!(
        connect(INTERNATIONAL, "api-key", json!({"key":"sk-payg-fixture"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    for (provider, base, wrong_base, method, input, key) in [
        (
            INTERNATIONAL,
            INTERNATIONAL_BASE,
            CHINA_BASE,
            "api-key",
            json!({"key": PERSONAL_KEY}),
            PERSONAL_KEY,
        ),
        (CHINA, CHINA_BASE, INTERNATIONAL_BASE, "environment-key", json!({}), TEAM_KEY),
    ] {
        let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
        let catalog_send = send.clone();
        let app = Router::new()
            .route("/compatible-mode/v1/models", get(move |headers: HeaderMap| async move {
                let bearer = headers[AUTHORIZATION].to_str().unwrap();
                catalog_send.send(("models", bearer.to_owned(), Value::Null)).unwrap();
                let mut data = vec![json!({"id": MODEL}), json!({"id": UNLISTED_MODEL})];
                if bearer == format!("Bearer {TEAM_KEY}") {
                    data.push(json!({"id": ADDITIONAL_MODEL}));
                }
                Json(json!({"data": data}))
            }))
            .route("/compatible-mode/v1/chat/completions", axum::routing::post(
                move |headers: HeaderMap, Json(body): Json<Value>| {
                    let send = send.clone();
                    async move {
                        let limited = body["max_tokens"] == 11;
                        send.send(("chat", headers[AUTHORIZATION].to_str().unwrap().to_owned(), body)).unwrap();
                        if limited {
                            StatusCode::TOO_MANY_REQUESTS.into_response()
                        } else {
                            ([( "content-type", "text/event-stream" )], concat!(
                                "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"qwen3.7-plus\",",
                                "\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"fixture text\"},\"finish_reason\":null}]}\n\n",
                                "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"qwen3.7-plus\",",
                                "\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n"
                            )).into_response()
                        }
                    }
                },
            ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let _upstream = AbortOnDropHandle::new(tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        }));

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
        client
            .post(format!("{gateway}/provider/connections/{id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let scope = tenant.clone();
        let invoke = async move {
            use crate::provider::provider;
            let _ = provider::list().await.unwrap();
            assert!(provider::get_model_for_connection("alibaba", MODEL, &id).await.is_err());
            assert!(
                provider::get_model_for_connection("alibaba-coding-plan", MODEL, &id)
                    .await
                    .is_err()
            );
            assert!(
                provider::get_model_for_connection(provider, UNLISTED_MODEL, &id).await.is_err()
            );
            assert_eq!(
                provider::get_model_for_connection(provider, ADDITIONAL_MODEL, &id).await.is_ok(),
                key == TEAM_KEY,
            );
            let model = provider::get_model_for_connection(provider, MODEL, &id).await.unwrap();
            assert_eq!(model.api.url, base);
            assert_eq!(model.api.adapter, "openai-compatible");
            let connection = model.connection().unwrap();
            let binding = ConnectionRelayIdentity {
                relay: RelayIdentity {
                    tenant: scope,
                    project: agent_project::instance::project().unwrap().id,
                    session: "ses_alibaba_token:ordinary".into(),
                    provider: provider.into(),
                    model: MODEL.into(),
                    generation: 0,
                },
                connection_id: connection.id.clone(),
                revision: connection.revision.clone(),
            };
            let credential =
                super::relay::credential(&binding, agent_project::instance::directory())
                    .await
                    .unwrap();
            let transport = ProviderTransport::new().unwrap();
            let path = if provider == CHINA { "/v1/messages" } else { "/v1/chat/completions" };
            let execute = |model: Model, max_tokens| {
                let transport = &transport;
                let binding = &binding;
                let credential = &credential;
                async move {
                    let body = json!({
                        "model": MODEL,
                        "messages": [{"role":"user","content":"hello"}],
                        "max_tokens": max_tokens,
                        "stream": true
                    });
                    transport
                        .execute_bound(
                            binding,
                            &model,
                            credential,
                            path,
                            &serde_json::to_vec(&body).unwrap(),
                            CancellationToken::new(),
                        )
                        .await
                }
            };
            let response = execute(model.clone(), 10).await.unwrap();
            let stream = to_bytes(response.into_body(), 4096).await.unwrap();
            assert!(std::str::from_utf8(&stream).unwrap().contains("fixture text"));
            assert_eq!(
                execute(model.clone(), 11).await.unwrap_err(),
                StatusCode::TOO_MANY_REQUESTS
            );
            let mut wrong_region = model;
            wrong_region.api.url = wrong_base.to_owned();
            assert_eq!(
                with_loopback_alibaba_token(wrong_base, address, execute(wrong_region, 10))
                    .await
                    .unwrap_err(),
                StatusCode::FORBIDDEN
            );
        };
        with_loopback_alibaba_token(
            base,
            address,
            crate::session::ui_store::with_tenant_scope(
                tenant.clone(),
                agent_project::instance::provide(
                    std::env::current_dir().unwrap(),
                    None,
                    move || Box::pin(invoke),
                ),
            ),
        )
        .await
        .unwrap();

        for (path, limit) in [("models", Value::Null), ("chat", json!(10)), ("chat", json!(11))] {
            let (actual_path, bearer, body) = requests.try_recv().unwrap();
            assert_eq!(actual_path, path);
            assert_eq!(bearer, format!("Bearer {key}"));
            assert_eq!(body["max_tokens"], limit);
            if path == "chat" {
                assert_eq!(body["model"], MODEL);
            }
        }
        assert!(requests.try_recv().is_err());
    }

    for (provider, key) in
        [("alibaba", "sk-payg-fixture"), ("alibaba-coding-plan", "sk-sp-coding-fixture")]
    {
        let saved = connect(provider, "api-key", json!({"key":key}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let ProviderConnectResult::Connected { connection } = saved else {
            panic!("expected a saved connection");
        };
        assert_eq!(connection.provider_id, provider);
        client
            .post(format!("{gateway}/provider/connections/{}/select", connection.connection_id))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
    }
}
