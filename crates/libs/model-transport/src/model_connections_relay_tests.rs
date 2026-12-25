use super::*;
use axum::{
    Router,
    body::{Bytes, to_bytes},
    extract::OriginalUri,
    http::{HeaderMap, Uri},
    routing::post,
};
use model_protocols::{
    ModelProtocol, ProtocolAuthentication, ProtocolEndpoint, ProtocolEvidence,
    ProtocolEvidenceKind, ProtocolModelScope,
};
use serde_json::{Value, json};

#[cfg(feature = "test-support")]
#[path = "tencent_coding_tests.rs"]
mod tencent_coding_tests;

#[cfg(feature = "test-support")]
#[path = "tencent_token_tests.rs"]
mod tencent_token_tests;

const ENV_KEY: &str = "SHIJU_TEST_MODEL_CONNECTION_BILLING_KEY";
const WIRE: &str = concat!(
    "data: {\"id\":\"chatcmpl-fixture\",\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"type\":\"function\",\"function\":{\"name\":\"lookup\",\"arguments\":\"{}\"}}]}}]}\n\n",
    "data: {\"id\":\"chatcmpl-fixture\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
    "data: {\"id\":\"chatcmpl-fixture\",\"object\":\"chat.completion.chunk\",\"model\":\"subscription-model\",\"choices\":[],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":3,\"total_tokens\":8}}\n\n",
    "data: [DONE]\n\n"
);

fn identity() -> RelayIdentity {
    RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session".into(),
        provider: "fixture".into(),
        model: "selected".into(),
        generation: 1,
    }
}

fn provider(address: std::net::SocketAddr) -> provider::Info {
    let url = format!("http://{address}/subscription/chat/completions");
    let model = provider::Model {
        id: "selected".into(),
        provider_id: "fixture".into(),
        api: provider::ApiInfo {
            id: "subscription-model".into(),
            url: url.clone(),
            adapter: "openai-compatible".into(),
            protocols: Some(vec![ProtocolEndpoint {
                protocol: ModelProtocol::Chat,
                url,
                deployment: "subscription".into(),
                authentication: ProtocolAuthentication::OAuthBearer {},
                models: ProtocolModelScope::Models { ids: vec!["subscription-model".into()] },
                evidence: vec![ProtocolEvidence {
                    kind: ProtocolEvidenceKind::Configuration,
                    source: "fixture account grant".into(),
                    reference: "localhost".into(),
                    checked_at: "2026-12-01".into(),
                }],
            }]),
        },
        name: "Selected".into(),
        family: None,
        capabilities: {
            let mut capabilities = provider::default_model_capabilities();
            capabilities.catalog_execution = Some(model_types::CatalogExecutionCapabilities {
                input: Some(capabilities.input.clone()),
                tool_calls_unsupported: false,
                connection: Some(model_types::ModelConnectionRef {
                    id: "subscription".into(),
                    revision: "selection-a".into(),
                }),
            });
            capabilities
        },
        cost: serde_json::from_value(json!({"input":0,"output":0,"cache":{"read":0,"write":0}}))
            .unwrap(),
        limit: provider::ModelLimit { context: 2048, input: None, output: 1024 },
        status: "active".into(),
        options: Default::default(),
        headers: Default::default(),
        release_date: String::new(),
        variants: Default::default(),
    };
    provider::Info {
        id: "fixture".into(),
        name: "Fixture".into(),
        source: provider::ProviderSource::Api,
        key: None,
        env: vec![ENV_KEY.into()],
        options: Default::default(),
        models: [(model.id.clone(), model)].into(),
    }
}

async fn upstream() -> (
    std::net::SocketAddr,
    tokio::sync::mpsc::UnboundedReceiver<(Uri, HeaderMap, Value)>,
    tokio::task::JoinHandle<()>,
) {
    let (capture, requests) = tokio::sync::mpsc::unbounded_channel();
    let router = Router::new().fallback(post(
        move |OriginalUri(uri): OriginalUri, headers: HeaderMap, body: Bytes| {
            let capture = capture.clone();
            async move {
                use axum::response::IntoResponse;
                let value: Value = serde_json::from_slice(&body).unwrap();
                let status = value["fixture_status"].as_u64();
                capture.send((uri, headers, value)).unwrap();
                if let Some(status) = status {
                    return (
                        StatusCode::from_u16(status.try_into().unwrap()).unwrap(),
                        "private upstream error",
                    )
                        .into_response();
                }
                ([("content-type", "text/event-stream")], WIRE).into_response()
            }
        },
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (address, requests, server)
}

#[tokio::test]
async fn ordinary_bound_gemini_maps_effort_and_replays_signed_tool_results() {
    let (capture, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let router = Router::new().fallback(post(
        move |OriginalUri(uri): OriginalUri, headers: HeaderMap, body: Bytes| {
            let capture = capture.clone();
            async move {
                let body: Value = serde_json::from_slice(&body).unwrap();
                let is_continuation = body["contents"].as_array().unwrap().len() > 1;
                capture.send((uri, headers, body)).unwrap();
                let parts = if is_continuation {
                    json!([{"text": "done"}])
                } else {
                    json!([
                        {"text":"thought summary","thought":true},
                        {"functionCall":{"id":"native-call","name":"lookup","args":{"key":4}},
                            "thoughtSignature":"opaque-fixture"},
                    ])
                };
                let frame = json!({
                    "modelVersion":"subscription-model",
                    "candidates":[{"index":0,"content":{"role":"model","parts":parts},"finishReason":"STOP"}],
                    "usageMetadata":{"promptTokenCount":10,"candidatesTokenCount":2,"thoughtsTokenCount":5},
                });
                ([("content-type", "text/event-stream")], format!("data: {frame}\n\n"))
            }
        },
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let _server = tokio_util::task::AbortOnDropHandle::new(server);
    let mut model = provider(address).models.remove("selected").unwrap();
    model.api.url = format!("http://{address}/v1beta");
    model.api.adapter = "google".into();
    model.api.protocols = None;
    model.capabilities.reasoning = true;
    model.capabilities.reasoning_options = Some(vec![model_types::ReasoningOption::Effort {
        values: vec!["high".into()],
    }]);
    let mut binding = subscription_binding();
    binding.relay.session = "gemini-chat-test:ordinary".into();
    let credential = BoundCredential::api_key("fixture-key".into()).unwrap();
    let execute = async |body: &Value| {
        ProviderTransport::new().unwrap().execute_bound(
            &binding, &model, &credential, "/v1/chat/completions",
            body.to_string().as_bytes(), CancellationToken::new(),
        ).await
    };

    let user = json!({"role":"user","content":"look up key 4"});
    let mut body = json!({"model":"selected","stream":true,"messages":[user.clone()],"reasoning_effort":"low"});
    assert_eq!(execute(&body).await.unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(requests.try_recv().is_err());

    body["reasoning_effort"] = "high".into();
    let response = execute(&body).await.unwrap();
    let wire = to_bytes(response.into_body(), 16_384).await.unwrap();
    let wire = std::str::from_utf8(&wire).unwrap();
    assert!(!wire.contains("opaque-fixture") && !wire.contains("thought summary"));
    let frame = wire.lines().filter_map(|line| line.strip_prefix("data: "))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|frame| frame["choices"][0]["finish_reason"] == "tool_calls").unwrap();
    assert_eq!(frame["usage"]["completion_tokens"], 7);
    assert_eq!(frame["usage"]["completion_tokens_details"]["reasoning_tokens"], 5);
    let mut call = frame["choices"][0]["delta"]["tool_calls"][0].clone();
    call.as_object_mut().unwrap().remove("index");
    let (uri, headers, sent) = requests.try_recv().unwrap();
    assert!(uri.path().ends_with(":streamGenerateContent"));
    assert_eq!(headers["x-goog-api-key"], "fixture-key");
    assert_eq!(sent["generationConfig"]["thinkingConfig"], json!({"thinkingLevel":"HIGH"}));
    assert!(sent.get("reasoning_effort").is_none());
    let id = call["id"].clone();
    body["messages"] = json!([
        user, {"role":"assistant","tool_calls":[call]},
        {"role":"tool","tool_call_id":id,"content":"42"},
    ]);
    let response = execute(&body).await.unwrap();
    let wire = to_bytes(response.into_body(), 16_384).await.unwrap();
    assert!(std::str::from_utf8(&wire).unwrap().contains("done"));
    let (_, _, sent) = requests.try_recv().unwrap();
    assert_eq!(sent["contents"][1]["parts"][0]["thoughtSignature"], "opaque-fixture");
    assert_eq!(sent["contents"][1]["parts"][0]["functionCall"]["id"], "native-call");
    assert_eq!(sent["contents"][2]["parts"][0]["functionResponse"]["id"], "native-call");
}

#[cfg(feature = "test-support")]
#[tokio::test]
async fn model_connection_stepfun_plan_transport_pins_bearer_and_returns_upstream_status() {
    const CHINA: &str = "https://api.stepfun.com/step_plan/v1";
    const GLOBAL: &str = "https://api.stepfun.ai/step_plan/v1";
    const STANDARD: &str = "https://api.stepfun.com/v1";
    let (address, mut requests, server) = upstream().await;
    let _server = tokio_util::task::AbortOnDropHandle::new(server);
    let transport = ProviderTransport::new().unwrap();
    let binding = subscription_binding();
    let mut info = provider(address);
    let model = info.models.get_mut("selected").unwrap();
    model.api.protocols = None;
    for (base, other_region, key) in [
        (CHINA, GLOBAL, "fixture-cn"),
        (GLOBAL, CHINA, "fixture-global"),
    ] {
        model.api.url = base.into();
        let credential = BoundCredential::stepfun_plan(key.into(), &model.api).unwrap();
        let execute = |model: provider::Model, status: Option<u16>| {
            let transport = &transport;
            let binding = &binding;
            let credential = &credential;
            async move {
                let body = json!({
                    "model": "selected", "messages": [], "stream": true, "fixture_status": status,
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
        with_loopback_stepfun(base, address, async {
            let response = execute(model.clone(), None).await.unwrap();
            assert_eq!(to_bytes(response.into_body(), 4096).await.unwrap(), WIRE);
            for status in [StatusCode::TOO_MANY_REQUESTS, StatusCode::NOT_FOUND] {
                assert_eq!(
                    execute(model.clone(), Some(status.as_u16()))
                        .await
                        .unwrap_err(),
                    status
                );
            }
            for url in [other_region, STANDARD] {
                let mut wrong_target = model.clone();
                wrong_target.api.url = url.into();
                assert_eq!(
                    execute(wrong_target, None).await.unwrap_err(),
                    StatusCode::FORBIDDEN
                );
            }
        })
        .await;
        for _ in 0..3 {
            let (uri, headers, _) = requests.try_recv().unwrap();
            assert_eq!(uri.path(), "/step_plan/v1/chat/completions");
            assert_eq!(headers["authorization"], format!("Bearer {key}"));
        }
        assert!(requests.try_recv().is_err());
    }
}

#[tokio::test]
async fn model_connection_openrouter_key_attributes_bound_chat() {
    let (address, mut requests, server) = upstream().await;
    let transport = ProviderTransport::new().unwrap();
    let mut info = provider(address);
    let model = info.models.get_mut("selected").unwrap();
    model.api.protocols = None;
    let mut binding = subscription_binding();
    let credential = BoundCredential::api_key("fixture-openrouter-key".into()).unwrap();
    let body = serde_json::to_vec(&json!({
        "model": "selected",
        "messages": [{"role":"user","content":"hello"}],
        "stream": true
    }))
    .unwrap();

    for (provider, attributed) in [("openrouter", true), ("fixture", false)] {
        model.provider_id = provider.into();
        binding.relay.provider = provider.into();
        let response = transport
            .execute_bound(
                &binding,
                model,
                &credential,
                "/v1/chat/completions",
                &body,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        let response = to_bytes(response.into_body(), 4096).await.unwrap();
        assert!(!response.is_empty());
        let (uri, headers, body) = requests.try_recv().unwrap();
        assert_eq!(uri.path(), "/subscription/chat/completions");
        assert_eq!(headers["authorization"], "Bearer fixture-openrouter-key");
        assert_eq!(body["model"], "subscription-model");
        if attributed {
            assert_eq!(headers["http-referer"], "https://github.com/hunzhiwange/shiju");
            assert_eq!(headers["x-title"], "ShiJu");
        } else {
            assert!(!headers.contains_key("http-referer"));
            assert!(!headers.contains_key("x-title"));
        }
    }
    server.abort();
}

#[tokio::test]
async fn model_connections_relay_streams_tool_round_trip_under_bound_credential() {
    agent_env::set(ENV_KEY, "billing-key");
    let (address, mut requests, server) = upstream().await;
    let info = provider(address);
    let transport = ProviderTransport::new().unwrap();
    let binding = subscription_binding();
    let model = &info.models["selected"];
    let credential = subscription(&model.api.url);
    let body = json!({
        "model": "selected", "stream": true,
        "messages": [
            {"role":"assistant","tool_calls":[{"id":"call_1","type":"function","function":{"name":"lookup","arguments":"{}"}}]},
            {"role":"tool","tool_call_id":"call_1","content":"result"}
        ],
        "tools":[{"type":"function","function":{"name":"lookup","parameters":{"type":"object"}}}]
    });
    let response = transport
        .execute_bound(
            &binding,
            model,
            &credential,
            "/v1/chat/completions",
            body.to_string().as_bytes(),
            CancellationToken::new(),
        )
        .await;
    let response = response.unwrap();
    assert_eq!(to_bytes(response.into_body(), 8192).await.unwrap(), WIRE);
    let (uri, headers, request) = requests.try_recv().unwrap();
    assert_eq!(uri.path(), "/subscription/chat/completions");
    assert_eq!(headers["authorization"], "Bearer subscription-key");
    assert_eq!(headers["x-fixture-account"], "selected-account");
    assert_eq!(request["model"], "subscription-model");
    assert_eq!(request["messages"], body["messages"]);
    assert_eq!(request["tools"], body["tools"]);

    let mut legacy = info.clone();
    let legacy_api = &mut legacy.models.get_mut("selected").unwrap().api;
    legacy_api.url = format!("http://{address}/billing/chat/completions");
    legacy_api.protocols = None;
    let legacy_model = &legacy.models["selected"];
    let response = transport
        .execute_model(
            &binding.relay,
            legacy_model,
            CredentialSource::Legacy(&legacy),
            BoundRequest {
                path: "/v1/chat/completions",
                body: body.to_string().as_bytes(),
                claude_responses_effort: None,
            },
            CancellationToken::new(),
        )
        .await;
    agent_env::remove(ENV_KEY);
    assert!(response.is_ok());
    let (uri, headers, _) = requests.try_recv().unwrap();
    assert_eq!(uri.path(), "/billing/chat/completions");
    assert_eq!(headers["authorization"], "Bearer billing-key");
    assert!(!headers.contains_key("x-fixture-account"));
    server.abort();
}

fn subscription_binding() -> ConnectionRelayIdentity {
    ConnectionRelayIdentity {
        relay: identity(),
        connection_id: "subscription".into(),
        revision: "selection-a".into(),
    }
}

fn subscription(url: &str) -> BoundCredential {
    let mut headers = HeaderMap::new();
    headers.insert("authorization", "Bearer subscription-key".parse().unwrap());
    headers.insert("x-fixture-account", "selected-account".parse().unwrap());
    BoundCredential::fixture_subscription(url.parse().unwrap(), headers)
}

#[tokio::test]
async fn model_connections_relay_rejects_switch_wrong_target_and_cancellation_before_http() {
    let (address, mut requests, server) = upstream().await;
    let info = provider(address);
    let model = &info.models["selected"];
    let transport = ProviderTransport::new().unwrap();
    let binding = subscription_binding();
    let credential = subscription(&model.api.url);
    let other_target = subscription(&format!("http://{address}/billing/chat/completions"));
    let missing =
        BoundCredential::fixture_subscription(model.api.url.parse().unwrap(), HeaderMap::new());
    let api_key = BoundCredential::api_key("billing-key".into()).unwrap();
    let changed = ConnectionRelayIdentity { revision: "selection-b".into(), ..binding.clone() };
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    for (binding, credential, token, expected) in [
        (&changed, &credential, CancellationToken::new(), StatusCode::FORBIDDEN),
        (&binding, &other_target, CancellationToken::new(), StatusCode::FORBIDDEN),
        (&binding, &missing, CancellationToken::new(), StatusCode::UNAUTHORIZED),
        (&binding, &api_key, CancellationToken::new(), StatusCode::UNPROCESSABLE_ENTITY),
        (&binding, &credential, cancelled, StatusCode::REQUEST_TIMEOUT),
    ] {
        let result = transport
            .execute_bound(
                binding,
                model,
                credential,
                "/v1/chat/completions",
                br#"{"model":"selected","messages":[],"stream":true}"#,
                token,
            )
            .await;
        assert_eq!(result.unwrap_err(), expected);
        assert!(requests.try_recv().is_err());
    }
    server.abort();
}

#[tokio::test]
async fn model_connections_relay_propagates_denial_and_quota_without_a_billing_retry() {
    let (address, mut requests, server) = upstream().await;
    let info = provider(address);
    let model = &info.models["selected"];
    let transport = ProviderTransport::new().unwrap();
    let credential = subscription(&model.api.url);

    for status in [StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN, StatusCode::TOO_MANY_REQUESTS] {
        let body = json!({"model":"selected","messages":[],"stream":true,"fixture_status":status.as_u16()});
        let response = transport
            .execute_bound(
                &subscription_binding(),
                model,
                &credential,
                "/v1/chat/completions",
                body.to_string().as_bytes(),
                CancellationToken::new(),
            )
            .await;
        assert_eq!(response.unwrap_err(), status);
        let (uri, headers, _) = requests.try_recv().unwrap();
        assert_eq!(uri.path(), "/subscription/chat/completions");
        assert_eq!(headers["authorization"], "Bearer subscription-key");
        assert!(requests.try_recv().is_err());
    }
    server.abort();
}

#[cfg(feature = "test-support")]
#[tokio::test]
async fn model_connection_kuae_coding_sends_bearer_only_to_plan_chat() {
    use crate::{credential::KUAE_CODING_BASE, provider_transport::with_loopback_kuae_coding};

    let (address, mut requests, server) = upstream().await;
    let mut model = provider(address).models.remove("selected").unwrap();
    model.api.id = "GLM-4.7".into();
    model.api.url = KUAE_CODING_BASE.into();
    model.api.protocols = None;
    let binding = subscription_binding();
    let credential = BoundCredential::kuae_coding("kuae-fixture-key".into()).unwrap();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .proxy(reqwest::Proxy::custom(move |url| {
            (url.host_str() != Some("127.0.0.1")).then(|| format!("http://{address}"))
        }))
        .build()
        .unwrap();
    let transport = ProviderTransport::with_test_client(client);
    for status in [StatusCode::OK, StatusCode::UNAUTHORIZED] {
        let body = json!({
            "model": "selected", "messages": [], "stream": true,
            "fixture_status": (status != StatusCode::OK).then_some(status.as_u16()),
        });
        let response = with_loopback_kuae_coding(
            address,
            transport.execute_bound(
                &binding,
                &model,
                &credential,
                "/v1/chat/completions",
                body.to_string().as_bytes(),
                CancellationToken::new(),
            ),
        )
        .await;
        if status == StatusCode::OK {
            let stream = to_bytes(response.unwrap().into_body(), 8192).await.unwrap();
            assert_eq!(stream.as_ref(), WIRE.as_bytes());
        } else {
            assert_eq!(response.unwrap_err(), status);
        }
        let (uri, headers, body) = requests.try_recv().unwrap();
        assert_eq!(uri.path(), "/v1/chat/completions");
        assert_eq!(headers["authorization"], "Bearer kuae-fixture-key");
        assert_eq!(body["model"], "GLM-4.7");
    }

    model.api.url = "https://example.invalid/v1".into();
    let response = transport
        .execute_bound(
            &binding,
            &model,
            &credential,
            "/v1/chat/completions",
            br#"{"model":"selected","messages":[],"stream":true}"#,
            CancellationToken::new(),
        )
        .await;
    assert_eq!(response.unwrap_err(), StatusCode::FORBIDDEN);
    assert!(requests.try_recv().is_err());
    server.abort();
}

#[cfg(feature = "test-support")]
#[tokio::test]
async fn model_connection_alibaba_coding_converts_messages_and_keeps_quota_on_the_selected_host() {
    use crate::provider_transport::with_loopback_alibaba_coding;

    let (address, mut requests, server) = upstream().await;
    let transport = ProviderTransport::new().unwrap();
    let binding = subscription_binding();
    let bases = [
        "https://coding.dashscope.aliyuncs.com/v1",
        "https://coding-intl.dashscope.aliyuncs.com/v1",
    ];

    with_loopback_alibaba_coding(address, async {
        for (base, other_region) in bases.into_iter().zip(bases.into_iter().rev()) {
            let mut model = provider(address).models.remove("selected").unwrap();
            model.api.url = base.into();
            model.api.protocols = None;
            let credential = BoundCredential::alibaba_coding("sk-sp-fixture".into(), base).unwrap();
            let execute = |model: model_types::Model, max_tokens| {
                let transport = &transport;
                let binding = &binding;
                let credential = &credential;
                async move {
                    let body = json!({
                        "model": "selected",
                        "messages": [{"role": "user", "content": "hello"}],
                        "max_tokens": max_tokens,
                        "stream": true,
                        "tools": [{"name": "lookup", "input_schema": {"type": "object"}}],
                    });
                    transport
                        .execute_bound(
                            binding,
                            &model,
                            credential,
                            "/v1/messages",
                            body.to_string().as_bytes(),
                            CancellationToken::new(),
                        )
                        .await
                }
            };

            let response = execute(model.clone(), 10).await.unwrap();
            let stream = to_bytes(response.into_body(), 8192).await.unwrap();
            let stream = std::str::from_utf8(&stream).unwrap();
            assert!(stream.contains("tool_use") && stream.contains("lookup"), "{stream}");

            for wrong_base in [
                other_region,
                "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
                "https://token-plan.cn-beijing.maas.aliyuncs.com/compatible-mode/v1",
            ] {
                let mut misrouted = model.clone();
                misrouted.api.url = wrong_base.into();
                assert_eq!(execute(misrouted, 10).await.unwrap_err(), StatusCode::FORBIDDEN);
            }

            let (uri, headers, body) = requests.try_recv().unwrap();
            assert_eq!(uri.path(), "/v1/chat/completions");
            assert_eq!(headers["authorization"], "Bearer sk-sp-fixture");
            assert_eq!(body["model"], "subscription-model");
            assert_eq!(body.pointer("/tools/0/function/name"), Some(&json!("lookup")));

            let body = json!({
                "model": "selected", "messages": [], "stream": true, "fixture_status": 429
            });
            assert_eq!(
                transport
                    .execute_bound(
                        &binding,
                        &model,
                        &credential,
                        "/v1/chat/completions",
                        body.to_string().as_bytes(),
                        CancellationToken::new(),
                    )
                    .await
                    .unwrap_err(),
                StatusCode::TOO_MANY_REQUESTS
            );
            let (uri, headers, _) = requests.try_recv().unwrap();
            assert_eq!(uri.path(), "/v1/chat/completions");
            assert_eq!(headers["authorization"], "Bearer sk-sp-fixture");
            assert!(requests.try_recv().is_err());
        }
    })
    .await;
    server.abort();
}

#[cfg(feature = "test-support")]
#[tokio::test]
async fn model_connection_chatgpt_keeps_the_responses_endpoint_and_subscription_credential() {
    let (capture, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let router = Router::new().route(
        "/v1/responses",
        post(move |headers: HeaderMap, body: Bytes| {
            let capture = capture.clone();
            async move {
                use axum::response::IntoResponse;
                let request: Value = serde_json::from_slice(&body).unwrap();
                let exhausted = request["input"][0]["content"] == "exhausted";
                capture.send((headers, request)).unwrap();
                if exhausted {
                    return StatusCode::TOO_MANY_REQUESTS.into_response();
                }
                axum::response::Response::new(axum::body::Body::from(concat!(
                    "data: {\"type\":\"response.created\",\"response\":{\"object\":\"response\",\"status\":\"in_progress\",\"id\":\"upstream\"}}\n\n",
                    "data: {\"type\":\"response.completed\",\"response\":{\"object\":\"response\",\"status\":\"completed\",\"id\":\"upstream\",\"output\":[]}}\n\n"
                )))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut model = provider(address).models.remove("selected").unwrap();
    model.api.url = "https://api.openai.com/v1".into();
    model.api.adapter = "openai-responses".into();
    model.api.protocols = None;
    model.capabilities.input.image = true;
    model.capabilities.catalog_execution.as_mut().unwrap().input =
        Some(model.capabilities.input.clone());
    model.capabilities.reasoning = true;
    let bound = ConnectionRelayIdentity {
        relay: RelayIdentity { session: "session:copilot".into(), ..identity() },
        connection_id: "subscription".into(),
        revision: "selection-a".into(),
    };
    let credential = BoundCredential::chatgpt("fixture-subscription").unwrap();
    let transport = ProviderTransport::new().unwrap();
    let success = br#"{"model":"selected","input":[
        {"type":"message","role":"system","content":"instruction"},
        {"type":"reasoning","id":"rs_fixture","summary":[],"encrypted_content":"fixture-encrypted"},
        {"type":"message","role":"user","content":[{"type":"input_image","image_url":"data:image/png;base64,YQ=="}]}],
        "stream":true,"store":true,"temperature":0.2,
        "tools":[{"type":"function","name":"lookup","strict":true,"parameters":{
            "type":"object","additionalProperties":false,"required":["answers","default"],
            "properties":{"answers":{"type":"object","additionalProperties":false},
                          "default":{"type":"string","default":"initial"}}}}]}"#;
    let response = crate::provider_transport::with_loopback_chatgpt(
        address,
        transport.execute_bound(
            &bound,
            &model,
            &credential,
            "/v1/responses",
            success,
            CancellationToken::new(),
        ),
    )
    .await
    .unwrap();
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    let wire = to_bytes(response.into_body(), 8192).await.unwrap();
    assert!(std::str::from_utf8(&wire).unwrap().contains("response.completed"));
    let (headers, outgoing) = requests.recv().await.unwrap();
    assert_eq!(headers["authorization"], "Bearer fixture-subscription");
    assert_eq!(outgoing["model"], "subscription-model");
    assert_eq!(outgoing["input"][0]["role"], "developer");
    assert_eq!(outgoing["input"][1]["encrypted_content"], "fixture-encrypted");
    assert_eq!(outgoing["input"][2]["content"][0]["type"], "input_image");
    assert_eq!(outgoing["store"], false);
    assert_eq!(outgoing["stream"], true);
    assert!(outgoing.get("temperature").is_none());
    let tool = &outgoing["tools"][0];
    assert_eq!(tool["type"], "function");
    assert_eq!(tool["strict"], true);
    assert_eq!(tool["parameters"]["properties"]["answers"], json!({
        "type":"object", "additionalProperties":false, "properties":{}, "required":[],
    }));
    assert_eq!(tool["parameters"]["properties"]["default"], json!({"type":"string"}));

    let exhausted = br#"{"model":"selected","input":"exhausted","stream":true}"#;
    let error = crate::provider_transport::with_loopback_chatgpt(
        address,
        transport.execute_bound(
            &bound,
            &model,
            &credential,
            "/v1/responses",
            exhausted,
            CancellationToken::new(),
        ),
    )
    .await
    .err()
    .unwrap();
    assert_eq!(error, StatusCode::TOO_MANY_REQUESTS);
    let (headers, _) = requests.recv().await.unwrap();
    assert_eq!(headers["authorization"], "Bearer fixture-subscription");
    assert!(requests.try_recv().is_err());

    model.api.url = format!("http://{address}/v1");
    assert!(
        transport
            .execute_bound(
                &bound,
                &model,
                &credential,
                "/v1/responses",
                success,
                CancellationToken::new(),
            )
            .await
            .is_err()
    );
    assert!(requests.try_recv().is_err());
    server.abort();
}

#[cfg(feature = "test-support")]
#[tokio::test]
async fn openclaw_subscription_replays_tools_and_stops_after_cancellation_or_revocation() {
    use futures_util::{StreamExt, stream};
    use std::{convert::Infallible, time::Duration};

    let (capture, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let router = Router::new().route(
        "/v1/responses",
        post(move |headers: HeaderMap, body: Bytes| {
            let capture = capture.clone();
            async move {
                let (stream_closed, closed) = tokio::sync::oneshot::channel::<()>();
                let request: Value = serde_json::from_slice(&body).unwrap();
                capture.send((headers, request, closed)).unwrap();
                let hold = stream::poll_fn(move |_| {
                    let _until_stream_closes = &stream_closed;
                    std::task::Poll::Pending
                });
                let start = stream::once(async {
                    Ok::<_, Infallible>(Bytes::from_static(concat!(
                        "data: {\"type\":\"response.created\",\"response\":",
                        "{\"object\":\"response\",\"status\":\"in_progress\",\"id\":\"upstream\"}}\n\n"
                    ).as_bytes()))
                });
                axum::response::Response::builder()
                    .header("content-type", "text/event-stream")
                    .body(axum::body::Body::from_stream(start.chain(hold)))
                    .unwrap()
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let mut model = provider(address).models.remove("selected").unwrap();
    model.provider_id = "openai".into();
    model.api.url = "https://api.openai.com/v1".into();
    model.api.adapter = "openai-responses".into();
    model.api.protocols = None;
    model.capabilities.reasoning = true;
    let mut binding = subscription_binding();
    binding.relay.provider = "openai".into();
    binding.relay.session = "session:openclaw".into();
    let credential = BoundCredential::chatgpt("fixture-subscription").unwrap();
    let transport = ProviderTransport::new().unwrap();
    let input = br#"{"model":"selected","stream":true,"input":[
        {"role":"user","content":"Read the probe"},
        {"type":"reasoning","id":"rs_probe","summary":[],"encrypted_content":"fixture-ciphertext"},
        {"type":"function_call","call_id":"call_probe","name":"read","arguments":"{}"},
        {"type":"function_call_output","call_id":"call_probe","output":"fixture result"}
    ]}"#;
    let execute = |binding, cancel| {
        crate::provider_transport::with_loopback_chatgpt(
            address,
            transport.execute_bound(binding, &model, &credential, "/v1/responses", input, cancel),
        )
    };
    let cancel = CancellationToken::new();
    let response = execute(&binding, cancel.clone()).await.unwrap();
    let (headers, request, closed) = requests.recv().await.unwrap();
    assert_eq!(headers["authorization"], "Bearer fixture-subscription");
    assert_eq!(request["model"], "subscription-model");
    assert_eq!(request["store"], false);
    assert_eq!(request["include"], json!(["reasoning.encrypted_content"]));
    assert_eq!(request["input"][1]["encrypted_content"], "fixture-ciphertext");
    assert_eq!(request["input"][2]["call_id"], "call_probe");
    assert_eq!(request["input"][3]["call_id"], "call_probe");
    assert_eq!(request["input"][3]["output"], "fixture result");

    let mut body = response.into_body().into_data_stream();
    let timeout = Duration::from_secs(5);
    let frame = tokio::time::timeout(timeout, body.next()).await.unwrap().unwrap().unwrap();
    assert!(std::str::from_utf8(&frame).unwrap().contains("response.created"));
    cancel.cancel();
    assert!(tokio::time::timeout(timeout, body.next()).await.unwrap().is_none());
    assert!(tokio::time::timeout(timeout, closed).await.unwrap().is_err());
    let revoked = ConnectionRelayIdentity { revision: "revoked".into(), ..binding.clone() };
    assert_eq!(execute(&revoked, CancellationToken::new()).await.unwrap_err(), StatusCode::FORBIDDEN);
    assert!(requests.try_recv().is_err());
    server.abort();
}

#[cfg(all(feature = "test-support", not(target_arch = "wasm32")))]
#[tokio::test]
async fn model_connection_acp_routes_managed_codex_responses() {
    let (capture, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let router = Router::new().route(
        "/backend-api/codex/responses",
        post(move |headers: HeaderMap, body: Bytes| {
            let capture = capture.clone();
            async move {
                assert_eq!(headers["content-encoding"], "zstd");
                let json = zstd::stream::decode_all(body.as_ref()).unwrap();
                capture.send(serde_json::from_slice::<Value>(&json).unwrap()).unwrap();
                ([("content-type", "text/event-stream")], concat!(
                    "data: {\"type\":\"response.created\",\"response\":{\"object\":\"response\",\"status\":\"in_progress\",\"id\":\"upstream\",\"model\":\"subscription-model\"}}\n\n",
                    "data: {\"type\":\"response.completed\",\"response\":{\"object\":\"response\",\"status\":\"completed\",\"id\":\"upstream\",\"model\":\"subscription-model\",\"output\":[],\"usage\":{\"input_tokens\":2,\"output_tokens\":1}}}\n\n"
                ))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut model = provider(address).models.remove("selected").unwrap();
    model.provider_id = "openai".into();
    model.api.url = CODEX_OAUTH_RESPONSES_URL.into();
    model.api.adapter = "openai-responses".into();
    model.api.protocols = None;
    model.capabilities.temperature = false;
    model.capabilities.reasoning = true;
    let mut headers = HeaderMap::new();
    headers.insert("authorization", "Bearer synthetic-codex-account".parse().unwrap());
    let credential = BoundCredential::codex(
        CODEX_OAUTH_RESPONSES_URL.parse().unwrap(),
        headers,
        crate::quota_gate::Account(Default::default(), "acp-test".into(), "local".into(), "pi-vibe".into()),
    ).unwrap();
    let transport = ProviderTransport::new().unwrap();
    let responses = br#"{"model":"selected","input":[
        {"role":"system","content":"instruction"},
        {"type":"reasoning","id":"rs_fixture","summary":[],"encrypted_content":"fixture-encrypted"},
        {"role":"user","content":"hello"}],
        "stream":true,"store":true,"temperature":0.4,"max_output_tokens":128}"#;
    let chat = br#"{"model":"selected","messages":[{"role":"system","content":"instruction"},
        {"role":"user","content":"hello"}],"stream":true,"max_tokens":128}"#;
    for (agent, path, body) in [
        ("pi", "/v1/responses", responses.as_slice()),
        ("vibe", "/v1/responses", responses),
        ("kiro", "/v1/responses", responses),
        ("kimi", "/v1/responses", responses),
        ("opencode", "/v1/responses", responses),
        ("snow", "/v1/responses", responses),
        ("cursor", "/v1/chat/completions", chat),
    ] {
        let binding = ConnectionRelayIdentity {
            relay: RelayIdentity {
                session: format!("session:{agent}"), provider: "openai".into(), ..identity()
            },
            connection_id: "subscription".into(),
            revision: "selection-a".into(),
        };
        let response = with_loopback_chatgpt(
            address,
            transport.execute_bound(
                &binding, &model, &credential, path, body, CancellationToken::new(),
            ),
        ).await.unwrap();
        let wire = to_bytes(response.into_body(), 8192).await.unwrap();
        let wire = std::str::from_utf8(&wire).unwrap();
        let terminal = if agent == "cursor" { "data: [DONE]" } else { "response.completed" };
        assert!(wire.contains(terminal));
        let forwarded = requests.try_recv().unwrap();
        assert_eq!(forwarded["store"], false);
        assert_eq!(forwarded["input"][0]["role"], "developer");
        if agent != "cursor" {
            assert_eq!(forwarded["input"][1]["encrypted_content"], "fixture-encrypted");
        }
        assert!(forwarded.get("temperature").is_none());
        assert!(forwarded.get("max_output_tokens").is_none());
    }
    server.abort();
}

#[cfg(feature = "test-support")]
#[tokio::test]
async fn model_connection_kimi_code_preserves_effort_and_upstream_status() {
    use model_types::ReasoningOption;

    let (address, mut requests, server) = upstream().await;
    let base = "https://api.kimi.com/coding/v1";
    let mut model = provider(address).models.remove("selected").unwrap();
    model.api.url = base.into();
    model.api.protocols = None;
    model.capabilities.reasoning = true;
    model.capabilities.reasoning_options =
        Some(vec![ReasoningOption::Effort { values: vec!["low".into(), "max".into()] }]);
    let binding = ConnectionRelayIdentity {
        relay: identity(),
        connection_id: "subscription".into(),
        revision: "selection-a".into(),
    };
    let credential = BoundCredential::kimi_code("fixture-key".into(), base, "fixture-client").unwrap();
    let transport = ProviderTransport::new().unwrap();
    let execute = |body: Value| {
        let (transport, binding, model, credential) = (&transport, &binding, &model, &credential);
        with_loopback_kimi_code(address, async move {
            transport
                .execute_bound(
                    binding,
                    model,
                    credential,
                    "/v1/chat/completions",
                    body.to_string().as_bytes(),
                    CancellationToken::new(),
                )
                .await
        })
    };

    let mut body = json!({
        "model":"selected","messages":[{"role":"user","content":"hello"}],"stream":true,
    });
    for level in ["none", "invalid", "high"] {
        body["reasoning_effort"] = level.into();
        assert_eq!(execute(body.clone()).await.unwrap_err(), StatusCode::BAD_REQUEST);
    }
    assert!(requests.try_recv().is_err());

    body["reasoning_effort"] = "xhigh".into();
    let response = execute(body.clone()).await.unwrap();
    let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
    assert_eq!(bytes.as_ref(), WIRE.as_bytes());
    let (uri, headers, request) = requests.try_recv().unwrap();
    assert_eq!(uri.path(), "/coding/v1/chat/completions");
    assert_eq!(headers["authorization"], "Bearer fixture-key");
    assert_eq!(headers["user-agent"], "fixture-client");
    assert!(request.get("reasoning_effort").is_none());
    assert_eq!(request["thinking"], json!({"type":"enabled","effort":"max"}));

    body.as_object_mut().unwrap().remove("reasoning_effort");
    body["fixture_status"] = 403.into();
    assert_eq!(execute(body).await.unwrap_err(), StatusCode::FORBIDDEN);
    let (_, _, request) = requests.try_recv().unwrap();
    assert!(request.get("thinking").is_none());
    server.abort();
}

#[test]
fn model_connection_opencode_console_key_endpoint_and_metadata() {
    use crate::credential::BoundCredential;
    use reqwest::Url;

    let key = "oc_sk_fixture";
    let session = "ses_stable_fixture";
    let console = BoundCredential::opencode_console(key.into(), session, "shiju/fixture").unwrap();
    let go = BoundCredential::opencode_go(key.into(), session).unwrap();
    let routes = [
        (ModelProtocol::Chat, ProtocolAuthentication::Bearer {}, "openai/v1/chat/completions"),
        (ModelProtocol::Responses, ProtocolAuthentication::Bearer {}, "openai/v1/responses"),
        (
            ModelProtocol::Messages,
            ProtocolAuthentication::ApiKeyHeader { name: "x-api-key".into() },
            "anthropic/v1/messages",
        ),
        (
            ModelProtocol::Gemini,
            ProtocolAuthentication::ApiKeyHeader { name: "x-goog-api-key".into() },
            "google/v1beta/models/model-1:streamGenerateContent?alt=sse",
        ),
    ];
    for (protocol, authentication, path) in routes {
        let url = Url::parse(&format!("https://opencode.ai/inference/{path}")).unwrap();
        let endpoint = ProtocolEndpoint {
            protocol,
            url: url.to_string(),
            deployment: "fixture".into(),
            authentication,
            models: ProtocolModelScope::All {},
            evidence: Vec::new(),
        };
        let headers = console.headers(&endpoint, &url).unwrap();
        assert_eq!(headers["authorization"], format!("Bearer {key}"));
        assert_eq!(headers["x-opencode-session"], session);
        assert_eq!(headers["x-opencode-client"], "shiju");
        assert_eq!(headers["user-agent"], "shiju/fixture");
        assert_eq!(go.headers(&endpoint, &url).unwrap_err(), StatusCode::FORBIDDEN);
        let go_url = Url::parse(&format!("https://opencode.ai/inference/go/{path}")).unwrap();
        assert_eq!(console.headers(&endpoint, &go_url).unwrap_err(), StatusCode::FORBIDDEN);
        assert!(go.headers(&endpoint, &go_url).is_ok());
        let other_host = Url::parse(&format!("https://example.invalid/inference/{path}")).unwrap();
        assert_eq!(console.headers(&endpoint, &other_host).unwrap_err(), StatusCode::FORBIDDEN);
    }
}

#[cfg(feature = "test-support")]
#[tokio::test]
async fn model_connection_opencode_console_key_streams_only_on_console() {
    use crate::provider_transport::with_loopback_opencode_console;

    let (address, mut requests, server) = upstream().await;
    let mut model = provider(address).models.remove("selected").unwrap();
    model.api.url = "https://opencode.ai/inference/openai/v1".into();
    model.api.protocols = None;
    let binding = subscription_binding();
    let credential = BoundCredential::opencode_console(
        "oc_sk_fixture".into(),
        "ses_stable_fixture",
        "shiju/fixture",
    )
    .unwrap();
    let transport = ProviderTransport::new().unwrap();
    let body =
        br#"{"model":"selected","messages":[{"role":"user","content":"hello"}],"stream":true}"#;
    let response = with_loopback_opencode_console(
        address,
        transport.execute_bound(
            &binding,
            &model,
            &credential,
            "/v1/chat/completions",
            body,
            CancellationToken::new(),
        ),
    )
    .await
    .unwrap();
    let stream = to_bytes(response.into_body(), 8192).await.unwrap();
    assert_eq!(stream.as_ref(), WIRE.as_bytes());
    let (uri, headers, body_sent) = requests.try_recv().unwrap();
    assert_eq!(uri.path(), "/inference/openai/v1/chat/completions");
    assert_eq!(headers["authorization"], "Bearer oc_sk_fixture");
    assert_eq!(headers["x-opencode-session"], "ses_stable_fixture");
    assert_eq!(body_sent["model"], "subscription-model");

    model.api.url = "https://opencode.ai/inference/go/openai/v1".into();
    let response = with_loopback_opencode_console(
        address,
        transport.execute_bound(
            &binding,
            &model,
            &credential,
            "/v1/chat/completions",
            body,
            CancellationToken::new(),
        ),
    )
    .await;
    assert_eq!(response.unwrap_err(), StatusCode::FORBIDDEN);
    assert!(requests.try_recv().is_err());
    server.abort();
}

#[tokio::test]
async fn model_connection_snowflake_oauth_binds_cortex_chat_and_preserves_sse() {
    let (address, mut requests, server) = upstream().await;
    let transport = ProviderTransport::new().unwrap();
    let binding = subscription_binding();
    let mut model = provider(address).models.remove("selected").unwrap();
    model.api.url = format!("http://{address}/api/v2/cortex/v1");
    model.api.protocols = None;
    let credential = BoundCredential::snowflake_oauth("fixture-grant".into(), &model.api).unwrap();
    let request = |model: model_types::Model, output: Value| {
        let transport = &transport;
        let binding = &binding;
        let credential = &credential;
        async move {
            transport
                .execute_bound(
                    binding,
                    &model,
                    credential,
                    "/v1/chat/completions",
                    json!({
                        "model":"selected","messages":[],"stream":true,"max_tokens":32,
                        "fixture_status":output
                    })
                    .to_string()
                    .as_bytes(),
                    CancellationToken::new(),
                )
                .await
        }
    };

    let response = request(model.clone(), Value::Null).await.unwrap();
    assert_eq!(to_bytes(response.into_body(), 8192).await.unwrap(), WIRE);
    let (uri, headers, body) = requests.try_recv().unwrap();
    assert_eq!(uri.path(), "/api/v2/cortex/v1/chat/completions");
    assert_eq!(headers["authorization"], "Bearer fixture-grant");
    assert_eq!(headers["x-snowflake-authorization-token-type"], "OAUTH");
    assert_eq!(body["max_completion_tokens"], 32);
    assert!(body.get("max_tokens").is_none());

    assert_eq!(request(model.clone(), json!(401)).await.unwrap_err(), StatusCode::UNAUTHORIZED);
    requests.try_recv().unwrap();
    model.api.url = format!("http://{address}/other-account/api/v2/cortex/v1");
    assert_eq!(request(model, Value::Null).await.unwrap_err(), StatusCode::FORBIDDEN);
    assert!(requests.try_recv().is_err());
    server.abort();
}

#[tokio::test]
async fn model_connection_snowflake_pat_relay_checks_destination_and_expiry() {
    let (address, mut requests, server) = upstream().await;
    let transport = ProviderTransport::new().unwrap();
    let binding = subscription_binding();
    let mut model = provider(address).models.remove("selected").unwrap();
    model.api.url = format!("http://{address}/api/v2/cortex/v1");
    model.api.protocols = None;
    let credential = BoundCredential::snowflake_bearer("fixture-pat".into(), &model.api).unwrap();

    let result = transport
        .execute_bound(
            &binding,
            &model,
            &credential,
            "/v1/chat/completions",
            br#"{"model":"selected","messages":[],"stream":true,"max_tokens":32,"fixture_status":401}"#,
            CancellationToken::new(),
        )
        .await;
    assert_eq!(result.unwrap_err(), StatusCode::UNAUTHORIZED);
    let (uri, headers, body) = requests.try_recv().unwrap();
    assert_eq!(uri.path(), "/api/v2/cortex/v1/chat/completions");
    assert_eq!(headers["authorization"], "Bearer fixture-pat");
    assert!(!headers.contains_key("x-snowflake-authorization-token-type"));
    assert_eq!(body["max_completion_tokens"], 32);
    assert!(body.get("max_tokens").is_none());

    model.api.url = format!("http://{address}/other-account/api/v2/cortex/v1");
    let result = transport
        .execute_bound(
            &binding,
            &model,
            &credential,
            "/v1/chat/completions",
            br#"{"model":"selected","messages":[],"stream":true}"#,
            CancellationToken::new(),
        )
        .await;
    assert_eq!(result.unwrap_err(), StatusCode::FORBIDDEN);
    assert!(requests.try_recv().is_err());
    server.abort();
}

#[cfg(feature = "test-support")]
mod model_connection_acp_bound_protocol_bridge {
    use super::*;

    const CALL_ID: &str = "call_from_upstream";
    const CHAT: &str = "/v1/chat/completions";
    const MESSAGES: &str = "/v1/messages";
    const GEMINI: &str = "/v1beta/streamGenerateContent";

    fn responses_model(address: std::net::SocketAddr) -> model_types::Model {
        let mut model = provider(address).models.remove("selected").unwrap();
        model.api.url = "https://api.openai.com/v1".into();
        model.api.adapter = "openai-responses".into();
        model.api.protocols = None;
        model.capabilities.toolcall = true;
        model
    }

    type ResponsesFixture = (
        std::net::SocketAddr,
        tokio::sync::mpsc::UnboundedReceiver<(Uri, HeaderMap, Value)>,
        tokio::task::JoinHandle<()>,
    );

    async fn responses_api() -> ResponsesFixture {
        responses_api_inner(false).await
    }

    async fn responses_api_inner(with_reasoning: bool) -> ResponsesFixture {
        let (capture, requests) = tokio::sync::mpsc::unbounded_channel();

        let router = Router::new().fallback(post(
            move |OriginalUri(uri): OriginalUri, headers: HeaderMap, body: Bytes| {
                let capture = capture.clone();
                async move {
                    let request: Value = serde_json::from_slice(&body).unwrap();
                    let continued = request["input"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|item| item["type"] == "function_call_output");
                    let interrupted = request["input"].to_string().contains("interrupt fixture");
                    let auxiliary_title = ["Choose a Hermes title", "Choose an iFlow title", "Choose a Qwen title"]
                        .iter().any(|prompt| request["input"].to_string().contains(prompt));
                    let streaming = request["stream"] == true;
                    capture.send((uri, headers, request)).unwrap();

                    let usage = json!({"input_tokens":2,"output_tokens":3,"total_tokens":5});
                    let mut events = vec![json!({
                        "type":"response.created",
                        "response":{"id":"resp_fixture","object":"response","status":"in_progress"}
                    })];
                    let output = if auxiliary_title {
                        events.push(json!({"type":"response.output_text.delta","delta":"Rue editor"}));
                        json!([{"type":"message","id":"msg_title","role":"assistant","status":"completed",
                            "content":[{"type":"output_text","text":"Rue editor","annotations":[]}]}])
                    } else if continued {
                        json!([])
                    } else {
                        let reasoning = json!({"type":"reasoning","id":"rs_auggie","summary":[],
                            "encrypted_content":"fixture-auggie-ciphertext"});
                        let mut output = Vec::new();
                        if with_reasoning {
                            events.extend([
                                json!({"type":"response.output_item.added","output_index":0,
                                    "item":{"type":"reasoning","id":"rs_auggie","summary":[]}}),
                                json!({"type":"response.output_item.done","output_index":0,"item":reasoning}),
                            ]);
                            output.push(reasoning);
                        }
                        let output_index = output.len();
                        let mut call = json!({"type":"function_call","id":"fc_fixture",
                            "call_id":CALL_ID,"name":"lookup","arguments":"","status":"in_progress"});
                        events.push(json!({"type":"response.output_item.added",
                            "output_index":output_index,"item":call}));
                        events.push(json!({"type":"response.function_call_arguments.delta",
                            "output_index":output_index,"item_id":"fc_fixture","delta":"{\"key\":\"value\"}"}));
                        call["arguments"] = r#"{"key":"value"}"#.into();
                        call["status"] = "completed".into();
                        events.push(json!({"type":"response.function_call_arguments.done",
                            "output_index":output_index,"item_id":"fc_fixture","arguments":call["arguments"]}));
                        if !interrupted {
                            events.push(json!({"type":"response.output_item.done",
                                "output_index":output_index,"item":call}));
                        }
                        output.push(call);
                        json!(output)
                    };
                    let completed = json!({"id":"resp_fixture","object":"response",
                        "model":"subscription-model","status":"completed","output":output,"usage":usage});
                    let mut response = Response::builder();
                    let wire = if streaming {
                        if !interrupted {
                            events.push(json!({"type":"response.completed","response":completed}));
                        }
                        response = response.header("content-type", "text/event-stream");
                        events
                            .iter()
                            .map(|event| format!("data: {event}\n\n"))
                            .collect::<String>()
                    } else {
                        response = response.header("content-type", "application/json");
                        completed.to_string()
                    };
                    response.body(Body::from(wire)).unwrap()
                }
            },
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (address, requests, server)
    }

    fn chat_request() -> Value {
        json!({"model":"selected","stream":true,"messages":[{"role":"user","content":"look up"}],
            "tools":[{"type":"function","function":{"name":"lookup","parameters":{"type":"object"}}}]})
    }

    fn gemini_request() -> Value {
        json!({"model":"selected","contents":[{"role":"user","parts":[{"text":"look up"}]}],
            "tools":[{"functionDeclarations":[{"name":"lookup","parameters":{"type":"object"}}]}]})
    }

    fn messages_request() -> Value {
        json!({"model":"selected","stream":true,"system":"Use lookup.","max_tokens":128,
            "messages":[{"role":"user","content":"look up"}],
            "tools":[{"name":"lookup","input_schema":{"type":"object","properties":{}}}]})
    }

    fn data_frames(wire: &str) -> impl Iterator<Item = Value> + '_ {
        wire.lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .filter(|data| *data != "[DONE]")
            .map(|data| serde_json::from_str(data).unwrap())
    }

    async fn wire(response: Response) -> String {
        let bytes = to_bytes(response.into_body(), 16 * 1024).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn nova_subscription_replays_messages_tool_results_on_bound_responses() {
        check_managed_messages_subscription("nova").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn amp_subscription_replays_messages_tool_results_on_bound_responses() {
        check_managed_messages_subscription("amp-acp").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    async fn check_managed_messages_subscription(agent: &str) {
        let (address, mut requests, server) = responses_api_inner(true).await;
        let transport = ProviderTransport::new().unwrap();
        let mut binding = subscription_binding();
        binding.relay.session.push(':');
        binding.relay.session.push_str(agent);
        binding.relay.provider = "openai".into();
        let mut model = responses_model(address);
        model.provider_id = binding.relay.provider.clone();
        model.capabilities.reasoning = true;
        model.limit.context = 16_384;
        model.limit.output = 4096;
        let credential = BoundCredential::chatgpt("fixture-subscription").unwrap();
        let execute = |request: Value| {
            let (transport, binding, model, credential) = (&transport, &binding, &model, &credential);
            with_loopback_chatgpt(address, async move {
                transport
                    .execute_bound(
                        binding, model, credential, MESSAGES, request.to_string().as_bytes(),
                        CancellationToken::new(),
                    )
                    .await
            })
        };

        let mut request = messages_request();
        request["temperature"] = json!(1.0);
        if agent == "amp-acp" {
            request["thinking"] = json!({"type":"adaptive"});
        }
        let first = wire(execute(request.clone()).await.unwrap()).await;
        assert!(data_frames(&first).any(|event| event["type"] == "message_stop"));
        let (uri, headers, upstream) = requests.try_recv().unwrap();
        assert_eq!(uri.path(), "/v1/responses");
        assert_eq!(headers["authorization"], "Bearer fixture-subscription");
        assert_eq!(upstream["include"], json!(["reasoning.encrypted_content"]));
        assert_eq!(upstream["store"], false);
        assert!(upstream.get("max_output_tokens").is_none());
        assert!(upstream.get("temperature").is_none());
        assert!(upstream.get("reasoning").is_none());

        let signature = data_frames(&first)
            .find_map(|event| event["delta"]["signature"].as_str().map(str::to_owned))
            .unwrap();
        let tool = data_frames(&first)
            .find(|event| event["content_block"]["type"] == "tool_use")
            .unwrap();
        assert_eq!(tool["content_block"]["id"], CALL_ID);
        request["messages"].as_array_mut().unwrap().extend([
            json!({"role":"assistant","content":[
                {"type":"thinking","thinking":"","signature":signature},
                {"type":"tool_use","id":CALL_ID,"name":"lookup","input":{"key":"value"}}
            ]}),
            json!({"role":"user","content":[
                {"type":"tool_result","tool_use_id":CALL_ID,"content":"found"}
            ]}),
        ]);
        if agent == "amp-acp" {
            request["max_tokens"] = json!(4096);
            request["thinking"] = json!({"type":"enabled","budget_tokens":2048});
        }
        request["stream"] = false.into();
        let second: Value = serde_json::from_str(&wire(execute(request).await.unwrap()).await).unwrap();
        assert_eq!(second["stop_reason"], "end_turn");
        let (_, _, upstream) = requests.try_recv().unwrap();
        assert_eq!(upstream["stream"], true);
        assert_eq!(upstream["input"][1]["encrypted_content"], "fixture-auggie-ciphertext");
        assert_eq!(upstream["input"][2]["call_id"], CALL_ID);
        assert_eq!(upstream["input"][3]["call_id"], CALL_ID);
        server.abort();
    }

    #[tokio::test]
    async fn gemini_subscription_uses_the_bound_streaming_responses_route() {
        let (address, mut requests, server) = responses_api().await;
        let transport = ProviderTransport::new().unwrap();
        let mut binding = subscription_binding();
        binding.relay.provider = "openai".into();
        binding.relay.session = "gemini-loopback:gemini".into();
        let mut model = responses_model(address);
        model.provider_id = binding.relay.provider.clone();
        model.capabilities.reasoning = true;
        let credential = BoundCredential::chatgpt("fixture-subscription").unwrap();
        let mut body = gemini_request();
        body["generationConfig"]["maxOutputTokens"] = 128.into();
        let execute = |path, cancel| {
            let (transport, binding, model, credential, body) =
                (&transport, &binding, &model, &credential, &body);
            with_loopback_chatgpt(address, async move {
                transport
                    .execute_bound(binding, model, credential, path, body.to_string().as_bytes(), cancel)
                    .await
            })
        };
        let first = wire(execute(GEMINI, CancellationToken::new()).await.unwrap()).await;
        assert!(first.contains(CALL_ID));
        let (uri, _, upstream) = requests.try_recv().unwrap();
        assert_eq!(uri.to_string(), "/v1/responses");
        assert_eq!(upstream["model"], "subscription-model");
        assert_eq!(upstream["store"], false);
        assert_eq!(upstream["include"], json!(["reasoning.encrypted_content"]));
        assert!(upstream.get("max_output_tokens").is_none());
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert_eq!(
            execute(GEMINI, cancelled).await.unwrap_err(),
            StatusCode::REQUEST_TIMEOUT,
        );
        assert!(requests.try_recv().is_err());
        server.abort();
    }

    #[tokio::test]
    async fn chatgpt_streams_chat_and_gemini_tool_round_trips() {
        let (address, mut requests, server) = responses_api().await;
        let transport = ProviderTransport::new().unwrap();
        let bound = subscription_binding();
        let model = responses_model(address);
        let credential = BoundCredential::chatgpt("fixture-subscription").unwrap();
        let execute = |path: &'static str, body: Value| {
            let (transport, bound, model, credential) = (&transport, &bound, &model, &credential);
            with_loopback_chatgpt(address, async move {
                transport
                    .execute_bound(
                        bound,
                        model,
                        credential,
                        path,
                        body.to_string().as_bytes(),
                        CancellationToken::new(),
                    )
                    .await
            })
        };

        for (path, mut request) in [(CHAT, chat_request()), (GEMINI, gemini_request())] {
            let first = wire(execute(path, request.clone()).await.unwrap()).await;
            let (uri, headers, body) = requests.try_recv().unwrap();
            assert_eq!(uri.to_string(), "/v1/responses");
            assert_eq!(headers["authorization"], "Bearer fixture-subscription");
            assert_eq!(body["model"], "subscription-model");
            assert_eq!(body["store"], false);
            assert_eq!(body["stream"], true);
            assert_eq!(body["tools"][0]["type"], "function");

            if path == CHAT {
                let mut call = data_frames(&first)
                    .find_map(|chunk| chunk["choices"][0]["delta"]["tool_calls"].get(0).cloned())
                    .unwrap();
                assert_eq!(call["id"], CALL_ID);
                call.as_object_mut().unwrap().remove("index");
                request["messages"].as_array_mut().unwrap().extend([
                    json!({"role":"assistant","content":null,"tool_calls":[call]}),
                    json!({"role":"tool","tool_call_id":CALL_ID,"content":"found"}),
                ]);
            } else {
                let call = data_frames(&first)
                    .find_map(|chunk| {
                        chunk["candidates"][0]["content"]["parts"][0].get("functionCall").cloned()
                    })
                    .unwrap();
                assert_eq!(call["id"], CALL_ID);
                request["contents"].as_array_mut().unwrap().extend([
                    json!({"role":"model","parts":[{"functionCall":call}]}),
                    json!({"role":"user","parts":[{"functionResponse":{
                        "id":call["id"],"name":call["name"],"response":{"value":"found"}
                    }}]}),
                ]);
            }
            let second = wire(execute(path, request).await.unwrap()).await;
            assert!(
                if path == CHAT {
                    second.contains("data: [DONE]")
                } else {
                    second.contains("\"finishReason\":\"STOP\"")
                },
                "{second}"
            );
            let (_, _, body) = requests.try_recv().unwrap();
            assert_eq!(body["input"][1]["type"], "function_call");
            assert_eq!(body["input"][1]["call_id"], CALL_ID);
            assert_eq!(body["input"][2]["type"], "function_call_output");
            assert_eq!(body["input"][2]["call_id"], CALL_ID);
        }
        assert!(requests.try_recv().is_err());
        server.abort();
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn openclaw_chat_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("openclaw").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn codebuddy_subscription_replays_tool_history_without_sampling_parameters() {
        check_chat_subscription_tool_history("codebuddy").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn droid_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("droid").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn goose_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("goose").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn hermes_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("hermes").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn iflow_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("iflow").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn kilocode_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("kilocode").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn qoder_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("qoder").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn sigit_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("sigit").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn cortex_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("cortex-code").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn corust_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("corust-agent").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn harn_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("harn").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn junie_subscription_buffers_responses_and_replays_tool_history() {
        check_chat_subscription_tool_history("junie").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn mimo_code_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("mimo-code").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn aionrs_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("aionrs").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn omp_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("omp").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn poolside_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("poolside").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn stakpak_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("stakpak").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn qwen_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("qwen").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn trae_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("trae").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn autohand_subscription_buffers_responses_and_replays_tool_history() {
        check_chat_subscription_tool_history("autohand").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn deepagents_subscription_replays_bound_responses_tool_history() {
        check_chat_subscription_tool_history("deepagents").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn dimcode_subscription_streams_bound_responses_and_replays_tool_history() {
        check_chat_subscription_tool_history("dimcode").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn dirac_subscription_maps_chat_effort_and_replays_bound_tool_history() {
        check_chat_subscription_tool_history("dirac").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn glm_subscription_streams_bound_responses_and_replays_tool_history() {
        check_chat_subscription_tool_history("glm-acp-agent").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    async fn grok_subscription_streams_bound_responses_and_replays_tool_history() {
        check_chat_subscription_tool_history("grok").await;
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[tokio::test]
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    async fn vtcode_subscription_buffers_responses_and_replays_tool_history() {
        check_chat_subscription_tool_history("vtcode").await;
    }

    async fn check_chat_subscription_tool_history(agent: &str) {
        let (address, mut requests, server) = responses_api_inner(true).await;
        let transport = ProviderTransport::new().unwrap();
        let mut binding = subscription_binding();
        binding.relay.provider = "openai".into();
        binding.relay.session = format!("{agent}-loopback:{agent}");
        let mut model = responses_model(address);
        model.provider_id = "openai".into();
        model.capabilities.reasoning = true;
        model.capabilities.temperature = false;
        if matches!(agent, "dirac" | "goose" | "kilocode") {
            model.capabilities.reasoning_options = Some(vec![model_types::ReasoningOption::Effort {
                values: vec!["low".into()],
            }]);
        }
        if matches!(agent, "grok" | "omp") {
            model.capabilities.reasoning_options = Some(vec![model_types::ReasoningOption::Effort {
                values: vec!["high".into()],
            }]);
        }
        let credential = BoundCredential::chatgpt("fixture-subscription").unwrap();
        let execute = |binding, body: Value, cancel| {
            let (transport, model, credential) = (&transport, &model, &credential);
            with_loopback_chatgpt(address, async move {
                transport.execute_bound(
                    binding, model, credential, CHAT, body.to_string().as_bytes(), cancel,
                ).await
            })
        };
        let mut chat = chat_request();
        if agent == "poolside" {
            chat["stream_options"] = json!({"include_usage":true});
            chat["messages"][0]["content"] =
                json!([{"type":"text","text":"look up","cache_control":{"type":"ephemeral"}}]);
            chat["tools"][0]["cache_control"] = json!({"type":"ephemeral"});
            let mut unsupported = chat.clone();
            unsupported["messages"][0]["content"][0]["cache_control"]["type"] = json!("persistent");
            assert_eq!(
                execute(&binding, unsupported, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if agent == "grok" {
            chat["reasoning_effort"] = json!("high");
            chat["stream_options"] = json!({"include_usage": true});
            let mut unsupported = chat.clone();
            unsupported["reasoning_effort"] = json!("low");
            assert_eq!(
                execute(&binding, unsupported, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());

            let mut title = chat_request();
            title["tools"][0]["function"]["name"] = json!("session_title");
            title["tool_choice"] = json!({"type":"function","function":{"name":"session_title"}});
            title["max_tokens"] = json!(100);
            title["temperature"] = json!(0.5);
            assert_eq!(
                execute(&binding, title.clone(), CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
            title["temperature"] = json!(1.0);
            let reply = execute(&binding, title, CancellationToken::new()).await.unwrap();
            assert!(wire(reply).await.contains("data: [DONE]"));
            let (_, _, upstream) = requests.try_recv().unwrap();
            assert_eq!(upstream["tool_choice"]["name"], "session_title");
            assert!(upstream.get("temperature").is_none());
            assert!(upstream.get("max_output_tokens").is_none());
        }
        if agent == "omp" {
            chat["store"] = json!(false);
            chat["reasoning_effort"] = json!("high");
            chat["stream_options"] = json!({"include_usage": true});
            for (field, value) in [("store", json!(true)), ("reasoning_effort", json!("unsupported"))] {
                let mut unsupported = chat.clone();
                unsupported[field] = value;
                assert_eq!(
                    execute(&binding, unsupported, CancellationToken::new()).await.unwrap_err(),
                    StatusCode::UNPROCESSABLE_ENTITY,
                );
                assert!(requests.try_recv().is_err());
            }
        }
        if agent == "deepagents" {
            chat["stream_options"] = json!({"include_usage": true});
        }
        if agent == "corust-agent" {
            chat["temperature"] = json!(0.5);
            chat["stream_options"] = json!({"include_usage": true});
            let mut unsupported = chat.clone();
            unsupported["temperature"] = json!(0.7);
            assert_eq!(
                execute(&binding, unsupported, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if agent == "stakpak" {
            chat["temperature"] = json!(0.0);
            chat["stream_options"] = json!({"include_usage": true});
            let output_limit = chat.as_object_mut().unwrap().remove("max_tokens").unwrap_or(json!(500));
            chat["max_completion_tokens"] = output_limit;
            let mut unsupported = chat.clone();
            unsupported["temperature"] = json!(0.7);
            assert_eq!(
                execute(&binding, unsupported, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if matches!(agent, "dimcode" | "dirac" | "glm-acp-agent") {
            chat["stream_options"] = json!({"include_usage": true});
            chat["tool_choice"] = json!("auto");
        }
        if agent == "vtcode" {
            chat["stream"] = false.into();
            chat["tool_choice"] = json!("auto");
            let tool = &mut chat["tools"][0];
            tool["function"]["description"] = json!("Lookup tool");
            for field in ["name", "description", "parameters"] {
                tool[field] = tool["function"][field].clone();
            }
            let mut mismatched = chat.clone();
            mismatched["tools"][0]["name"] = json!("different-tool");
            assert_eq!(
                execute(&binding, mismatched, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if agent == "junie" {
            chat["stream"] = false.into();
            chat["user"] = json!("primary");
            chat["seed"] = json!(100000);
            chat["n"] = json!(1);
            chat["stop"] = json!(["</COMMAND>"]);
            chat["parallel_tool_calls"] = json!(false);
            let mut unsupported = chat.clone();
            unsupported["stop"] = json!(["different"]);
            assert_eq!(
                execute(&binding, unsupported, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if agent == "autohand" {
            chat["stream"] = false.into();
            chat["temperature"] = json!(0.7);
            let mut malformed = chat.clone();
            malformed["temperature"] = json!("invalid");
            assert_eq!(
                execute(&binding, malformed, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if agent == "hermes" {
            let mut auxiliary = json!({
                "model":"selected", "stream":false, "temperature":0.3, "max_tokens":500,
                "messages":[{"role":"user","content":"Choose a Hermes title"}]
            });
            let reply = execute(&binding, auxiliary.clone(), CancellationToken::new()).await.unwrap();
            assert_eq!(reply.headers()["content-type"], "application/json");
            let reply: Value = serde_json::from_str(&wire(reply).await).unwrap();
            assert_eq!(reply["choices"][0]["message"]["content"], "Rue editor");
            let (_, _, upstream) = requests.try_recv().unwrap();
            assert_eq!(upstream["stream"], true);
            assert!(upstream.get("temperature").is_none());
            assert!(upstream.get("max_output_tokens").is_none());

            auxiliary["temperature"] = json!("invalid");
            assert_eq!(
                execute(&binding, auxiliary, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if agent == "iflow" {
            let auxiliary = json!({
                "model":"selected", "temperature":0.6, "max_new_tokens":500,
                "messages":[{"role":"user","content":"Choose an iFlow title"}]
            });
            let reply = execute(&binding, auxiliary, CancellationToken::new()).await.unwrap();
            assert_eq!(reply.headers()["content-type"], "application/json");
            let reply: Value = serde_json::from_str(&wire(reply).await).unwrap();
            assert_eq!(reply["choices"][0]["message"]["content"], "Rue editor");
            let (_, _, upstream) = requests.try_recv().unwrap();
            assert_eq!(upstream["stream"], true);
            for field in ["temperature", "max_new_tokens", "max_output_tokens"] {
                assert!(upstream.get(field).is_none(), "{field}");
            }

            chat["top_p"] = json!(0.95);
            let output_limit = chat.as_object_mut().unwrap().remove("max_tokens").unwrap_or(json!(500));
            chat["max_new_tokens"] = output_limit;
            let mut malformed = chat.clone();
            malformed["max_tokens"] = json!(10);
            assert_eq!(
                execute(&binding, malformed, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if agent == "trae" {
            chat["tool_choice"] = json!("auto");
            chat["stream_options"] = json!({"include_usage":true});
        }
        if agent == "qwen" {
            let mut auxiliary = chat_request();
            auxiliary["stream"] = false.into();
            auxiliary["messages"][0]["content"] = "Choose a Qwen title".into();
            let reply = execute(&binding, auxiliary, CancellationToken::new()).await.unwrap();
            assert_eq!(reply.headers()["content-type"], "application/json");
            let reply: Value = serde_json::from_str(&wire(reply).await).unwrap();
            assert_eq!(reply["choices"][0]["message"]["content"], "Rue editor");
            let (_, _, upstream) = requests.try_recv().unwrap();
            assert_eq!(upstream["stream"], true);
            assert_eq!(upstream["tools"][0]["name"], "lookup");
            assert!(upstream.get("max_output_tokens").is_none());
        }
        if matches!(agent, "dirac" | "goose" | "kilocode") {
            let mut auxiliary = chat_request();
            auxiliary.as_object_mut().unwrap().remove("tools");
            auxiliary["messages"][0]["content"] = json!("Choose an auxiliary title");
            auxiliary["reasoning_effort"] = json!("high");
            assert_eq!(
                execute(&binding, auxiliary.clone(), CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
            auxiliary["reasoning_effort"] = json!("low");
            let reply = execute(&binding, auxiliary, CancellationToken::new()).await.unwrap();
            assert!(wire(reply).await.contains("data: [DONE]"));
            let (_, _, upstream) = requests.try_recv().unwrap();
            assert_eq!(upstream["reasoning"], json!({"effort":"low"}));
        }
        if matches!(agent, "dirac" | "kilocode") {
            chat["reasoning_effort"] = json!("low");
        }
        if agent == "droid" {
            chat["temperature"] = json!(1);
            let mut unsupported = chat.clone();
            unsupported["temperature"] = json!(0.5);
            assert_eq!(
                execute(&binding, unsupported, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if agent == "codebuddy" {
            let mut auxiliary = chat_request();
            auxiliary.as_object_mut().unwrap().remove("tools");
            auxiliary["messages"][0]["content"] = json!("auxiliary");
            auxiliary["cache_retention"] = json!("long");
            auxiliary["extra_vars"] = json!({"harnessMetadata":"fixture-private"});
            auxiliary["reasoning_effort"] = json!("none");
            auxiliary["reasoning_summary"] = json!("auto");
            let reply = execute(&binding, auxiliary, CancellationToken::new()).await.unwrap();
            assert!(wire(reply).await.contains("data: [DONE]"));
            let (_, _, upstream) = requests.try_recv().unwrap();
            for field in ["cache_retention", "extra_vars", "reasoning"] {
                assert!(upstream.get(field).is_none(), "{field}");
            }
            chat["messages"][0]["agent"] = json!("fixture-agent");
            chat["messages"][0]["conversationRequestId"] = json!("fixture-conversation");
            chat["messages"][0]["startsNewUserRequest"] = json!(true);
            chat["cache_retention"] = json!("long");
            chat["extra_vars"] = json!({"harnessMetadata":"fixture-private"});
            chat["temperature"] = json!(0.2);
            chat["top_p"] = json!(0.9);
            let mut malformed = chat.clone();
            malformed["temperature"] = json!("invalid");
            assert_eq!(
                execute(&binding, malformed, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        let first = wire(execute(&binding, chat.clone(), CancellationToken::new()).await.unwrap()).await;
        assert!(!first.contains("fixture-auggie-ciphertext"));
        let (uri, headers, upstream) = requests.try_recv().unwrap();
        assert_eq!(uri.path(), "/v1/responses");
        assert_eq!(headers["authorization"], "Bearer fixture-subscription");
        assert_eq!(upstream["store"], false);
        assert!(upstream.get("temperature").is_none());
        assert!(upstream.get("top_p").is_none());
        if matches!(agent, "dimcode" | "glm-acp-agent" | "stakpak") {
            assert_eq!(upstream["stream"], true);
            assert!(upstream.get("max_output_tokens").is_none());
        }
        assert!(!upstream.to_string().contains("fixture-conversation"));
        assert_eq!(upstream["include"], json!(["reasoning.encrypted_content"]));
        if matches!(agent, "grok" | "omp") {
            assert_eq!(upstream["reasoning"], json!({"effort":"high"}));
        }
        if matches!(agent, "dirac" | "kilocode") {
            assert_eq!(upstream["reasoning"], json!({"effort":"low"}));
        }
        let mut call = if matches!(agent, "autohand" | "junie" | "vtcode") {
            assert_eq!(upstream["stream"], true);
            let response: Value = serde_json::from_str(&first).unwrap();
            assert_eq!(response["choices"][0]["finish_reason"], "tool_calls");
            response["choices"][0]["message"]["tool_calls"][0].clone()
        } else {
            data_frames(&first)
                .find_map(|chunk| chunk["choices"][0]["delta"]["tool_calls"].get(0).cloned())
                .unwrap()
        };
        call.as_object_mut().unwrap().remove("index");
        let next_call_id = if agent == "droid" {
            call["id"] = json!("call_droid_rewritten");
            "call_droid_rewritten"
        } else {
            CALL_ID
        };
        chat["messages"].as_array_mut().unwrap().extend([
            json!({"role":"assistant","content":null,"tool_calls":[call]}),
            json!({"role":"tool","tool_call_id":next_call_id,"content":"found"}),
        ]);
        if agent == "poolside" {
            chat["messages"][2]["content"] =
                json!([{"type":"text","text":"found","cache_control":{"type":"ephemeral"}}]);
        }
        if agent == "grok" {
            let mut mismatched = chat.clone();
            mismatched["messages"][1]["model_id"] = json!("different-model");
            assert_eq!(
                execute(&binding, mismatched, CancellationToken::new()).await.unwrap_err(),
                StatusCode::FORBIDDEN,
            );
            assert!(requests.try_recv().is_err());
            chat["messages"][1]["model_id"] = json!("selected");
        }
        if agent == "trae" {
            chat["messages"][1]["tool_calls"][0]["index"] = json!(0);
            let mut malformed = chat.clone();
            malformed["messages"][1]["tool_calls"][0]["index"] = json!(-1);
            assert_eq!(
                execute(&binding, malformed, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if agent == "codebuddy" {
            chat["messages"][1]["content"] = json!([{"type":"text","text":"","annotations":[]}]);
            chat["messages"][1]["entryId"] = json!("fixture-entry");
            chat["messages"][1]["messageId"] = json!("fixture-assistant");
            chat["messages"][1]["queuePosition"] = json!(0);
            chat["messages"][1]["queueTotal"] = json!(4);
            chat["messages"][1]["stepSeq"] = json!(1);
            chat["messages"][2]["traceId"] = json!("fixture-trace");
            chat["messages"][2]["requestModelId"] = json!("fixture-model");
        }
        if agent == "codebuddy" {
            let mut annotated = chat.clone();
            annotated["messages"][1]["content"][0]["annotations"] = json!([{"type":"fixture"}]);
            assert_eq!(
                execute(&binding, annotated, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if agent == "deepagents" {
            chat["messages"][1]["name"] = json!("deepagents");
            let mut mismatched = chat.clone();
            mismatched["messages"][1]["name"] = json!("other");
            assert_eq!(
                execute(&binding, mismatched, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        if matches!(agent, "autohand" | "deepagents" | "harn" | "hermes") {
            chat["messages"][2]["name"] = json!("lookup");
            let mut mismatched = chat.clone();
            mismatched["messages"][2]["name"] = json!("different");
            assert_eq!(
                execute(&binding, mismatched, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY,
            );
            assert!(requests.try_recv().is_err());
        }
        let mut continuation = chat.clone();
        if agent == "junie" {
            continuation["messages"][2]["content"] = json!([{"type":"text","text":"found"}]);
        }
        if agent == "deepagents" {
            continuation["stream"] = false.into();
            continuation.as_object_mut().unwrap().remove("stream_options");
        }
        let second = wire(execute(&binding, continuation, CancellationToken::new()).await.unwrap()).await;
        if matches!(agent, "autohand" | "deepagents" | "junie" | "vtcode") {
            assert!(serde_json::from_str::<Value>(&second).unwrap()["choices"].is_array());
        } else {
            assert!(second.contains("data: [DONE]"));
        }
        let (_, _, upstream) = requests.try_recv().unwrap();
        assert_eq!(upstream["input"][1]["encrypted_content"], "fixture-auggie-ciphertext");
        assert_eq!(upstream["input"][2]["call_id"], CALL_ID);
        assert_eq!(upstream["input"][3]["call_id"], CALL_ID);
        assert_eq!(upstream["input"][3]["output"], "found");
        if agent == "droid" {
            let mut changed = chat.clone();
            changed["messages"][1]["tool_calls"][0]["function"]["arguments"] =
                json!("{\"key\":\"changed\"}");
            let reply = execute(&binding, changed, CancellationToken::new()).await.unwrap();
            assert!(wire(reply).await.contains("data: [DONE]"));
            let (_, _, upstream) = requests.try_recv().unwrap();
            assert_eq!(upstream["input"].as_array().unwrap().len(), 3);
            assert_eq!(upstream["input"][1]["call_id"], next_call_id);
            assert_eq!(upstream["input"][2]["call_id"], next_call_id);
        }
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert_eq!(
            execute(&binding, chat.clone(), cancelled).await.unwrap_err(),
            StatusCode::REQUEST_TIMEOUT,
        );
        let revoked = ConnectionRelayIdentity { revision: "revoked".into(), ..binding.clone() };
        assert_eq!(
            execute(&revoked, chat, CancellationToken::new()).await.unwrap_err(),
            StatusCode::FORBIDDEN,
        );
        assert!(requests.try_recv().is_err());
        server.abort();
    }

    #[tokio::test]
    async fn auggie_subscription_streams_and_replays_opaque_reasoning() {
        let (address, mut requests, server) = responses_api_inner(true).await;
        let mut binding = subscription_binding();
        binding.relay.provider = "openai".into();
        binding.relay.session = "auggie-loopback:auggie".into();
        let mut model = responses_model(address);
        model.provider_id = "openai".into();
        model.capabilities.reasoning = true;
        let credential = BoundCredential::chatgpt("fixture-subscription").unwrap();
        let execute = |body: Value| {
            let (binding, model, credential) = (&binding, &model, &credential);
            with_loopback_chatgpt(address, async move {
                ProviderTransport::new().unwrap().execute_bound(
                    binding, model, credential, CHAT, body.to_string().as_bytes(), CancellationToken::new(),
                ).await
            })
        };

        let continued = |mut request: Value, call: Value| {
            request["messages"].as_array_mut().unwrap().extend([
                json!({"role":"assistant","content":null,"tool_calls":[call]}),
                json!({"role":"tool","tool_call_id":CALL_ID,"content":"found"}),
            ]);
            request
        };
        let mut interrupted = chat_request();
        interrupted["messages"][0]["content"] = "interrupt fixture".into();
        let response = execute(interrupted.clone()).await.unwrap();
        assert!(to_bytes(response.into_body(), 16 * 1024).await.is_err());
        let _ = requests.try_recv().unwrap();
        let forged = json!({"id":CALL_ID,"type":"function","function":{"name":"lookup",
            "arguments":"{\"key\":\"value\"}"}});
        assert_eq!(execute(continued(interrupted, forged)).await.unwrap_err(), StatusCode::FORBIDDEN);
        assert!(requests.try_recv().is_err());

        let chat = chat_request();
        let first = wire(execute(chat.clone()).await.unwrap()).await;
        assert!(!first.contains("fixture-auggie-ciphertext"));
        assert!(first.contains("data: [DONE]"));
        let (_, _, upstream) = requests.try_recv().unwrap();
        assert_eq!(upstream["include"], json!(["reasoning.encrypted_content"]));
        assert_eq!(upstream["store"], false);
        let mut call = data_frames(&first)
            .find_map(|chunk| chunk["choices"][0]["delta"]["tool_calls"].get(0).cloned())
            .unwrap();
        call.as_object_mut().unwrap().remove("index");
        let second = wire(execute(continued(chat, call)).await.unwrap()).await;
        assert!(second.contains("data: [DONE]"));
        let (_, _, upstream) = requests.try_recv().unwrap();
        assert_eq!(upstream["input"][1]["encrypted_content"], "fixture-auggie-ciphertext");
        assert_eq!(upstream["input"][2]["call_id"], CALL_ID);
        assert_eq!(upstream["input"][3]["call_id"], CALL_ID);
        assert_eq!(upstream["input"][3]["output"], "found");
        server.abort();
    }

    #[tokio::test]
    async fn codex_chatgpt_replays_encrypted_reasoning_after_a_tool_call() {
        let (address, mut requests, server) = responses_api().await;
        let transport = ProviderTransport::new().unwrap();
        let mut bound = subscription_binding();
        bound.relay.session.push_str(":codex");
        let mut model = responses_model(address);
        model.capabilities.reasoning = true;
        let credential = BoundCredential::chatgpt("fixture-subscription").unwrap();
        let execute = |input: Value| {
            let (transport, bound, model, credential) = (&transport, &bound, &model, &credential);
            with_loopback_chatgpt(address, async move {
                let body = json!({"model":"selected","stream":true,"store":false,"input":input});
                transport.execute_bound(
                    bound,
                    model,
                    credential,
                    "/v1/responses",
                    body.to_string().as_bytes(),
                    CancellationToken::new(),
                ).await
            })
        };
        let reasoning = json!({"type":"reasoning","id":"rs_fixture","encrypted_content":"fixture-ciphertext",
            "summary":[{"type":"summary_text","text":"Inspect the source."}]});
        let input = json!([
            {"type":"message","role":"user","content":"Look up the value."},
            reasoning,
            {"type":"function_call","id":"fc_fixture","call_id":CALL_ID,"name":"lookup",
                "arguments":"{}","status":"completed"},
            {"type":"function_call_output","id":"fco_fixture","call_id":CALL_ID,"output":"found"}
        ]);
        let events = wire(execute(input).await.unwrap()).await;
        assert!(events.contains("response.completed"));
        let (_, _, outgoing) = requests.try_recv().unwrap();
        assert_eq!(outgoing["store"], false);
        assert_eq!(outgoing["input"][1], reasoning);
        assert_eq!(outgoing["input"][2]["call_id"], outgoing["input"][3]["call_id"]);

        for item in [
            json!({"type":"reasoning","id":"rs_fixture","summary":[]}),
            json!({"type":"reasoning","id":"rs_fixture","encrypted_content":"fixture-ciphertext",
                "summary":[{"type":"summary_text","text":"summary","id":"foreign"}]}),
        ] {
            assert_eq!(execute(json!([item])).await.unwrap_err(), StatusCode::FORBIDDEN);
        }
        assert_eq!(
            execute(json!([{"type":"item_reference","id":"rs_fixture"}])).await.unwrap_err(),
            StatusCode::UNPROCESSABLE_ENTITY,
        );
        assert!(requests.try_recv().is_err());
        server.abort();
    }

    #[tokio::test]
    async fn preserves_native_responses_and_bound_messages_on_their_authorized_routes() {
        let (address, mut requests, server) = responses_api().await;
        let transport = ProviderTransport::new().unwrap();
        let mut bound = subscription_binding();
        bound.relay.session.push_str(":ordinary");
        let model = responses_model(address);
        let api_key = BoundCredential::api_key("fixture-api-key".into()).unwrap();
        let plan = BoundCredential::chatgpt("fixture-subscription").unwrap();
        let execute = |credential, path: &'static str, body: Value| {
            let (transport, bound, model) = (&transport, &bound, &model);
            with_loopback_chatgpt(address, async move {
                transport
                    .execute_bound(
                        bound,
                        model,
                        credential,
                        path,
                        body.to_string().as_bytes(),
                        CancellationToken::new(),
                    )
                    .await
            })
        };
        let parameters = json!({"type":"object","properties":{"key":{
            "oneOf":[{"type":"string"},{"type":"integer"}]
        }},"additionalProperties":false,"required":["key"]});
        let namespace = json!({"type":"namespace","name":"catalog","description":"Catalog tools",
            "tools":[{"type":"function","name":"search","strict":false,
                "parameters":{"type":"object"}}]});
        let mut native = json!({"model":"selected","input":[{"role":"user","content":"look up"}],
            "stream":true,"tool_choice":{"type":"function","name":"lookup"},
            "tools":[{"type":"function","name":"lookup","strict":true,"parameters":parameters},
                namespace]});
        let events = wire(execute(&plan, "/v1/responses", native.clone()).await.unwrap()).await;
        assert!(events.contains("response.completed") && events.contains(CALL_ID));
        let (uri, headers, outgoing) = requests.try_recv().unwrap();
        assert_eq!(uri.to_string(), "/v1/responses");
        assert_eq!(headers["authorization"], "Bearer fixture-subscription");
        assert_eq!(outgoing["tools"], json!([
            {"type":"function","name":"lookup","strict":false,"parameters":parameters},
            namespace,
        ]));
        assert_eq!(outgoing["tool_choice"], native["tool_choice"]);

        native["input"].as_array_mut().unwrap().extend([
            json!({"type":"function_call","call_id":CALL_ID,"name":"lookup",
                "namespace":"shiju","arguments":"{}"}),
            json!({"type":"function_call_output","call_id":CALL_ID,"output":"found"}),
            json!({"type":"function_call","call_id":"call_catalog","name":"search",
                "namespace":"catalog","arguments":"{}"}),
            json!({"type":"function_call_output","call_id":"call_catalog","output":"found"}),
        ]);
        let events = wire(execute(&plan, "/v1/responses", native).await.unwrap()).await;
        assert!(events.contains("response.completed"));
        let (_, _, outgoing) = requests.try_recv().unwrap();
        assert!(outgoing["input"][1].get("namespace").is_none());
        assert_eq!(outgoing["input"][1]["call_id"], outgoing["input"][2]["call_id"]);
        assert_eq!(outgoing["input"][3]["namespace"], "catalog");

        let mut messages = messages_request();
        let first = wire(execute(&api_key, MESSAGES, messages.clone()).await.unwrap()).await;
        let tool = data_frames(&first)
            .find(|event| event["content_block"]["type"] == "tool_use")
            .unwrap()["content_block"]
            .clone();
        assert_eq!(tool["id"], CALL_ID);
        let arguments: String = data_frames(&first)
            .filter_map(|event| event["delta"]["partial_json"].as_str().map(str::to_owned))
            .collect();
        let input: Value = serde_json::from_str(&arguments).unwrap();
        let (uri, headers, outgoing) = requests.try_recv().unwrap();
        assert_eq!(uri.to_string(), "/v1/responses");
        assert_eq!(headers["authorization"], "Bearer fixture-api-key");
        assert_eq!(outgoing["max_output_tokens"], 128);
        assert_eq!(outgoing["instructions"], "Use lookup.");
        messages["messages"].as_array_mut().unwrap().extend([
            json!({"role":"assistant","content":[{"type":"tool_use","id":tool["id"],
                "name":tool["name"],"input":input}]}),
            json!({"role":"user","content":[{"type":"tool_result","tool_use_id":tool["id"],
                "content":"found"}]}),
        ]);
        messages["stream"] = false.into();
        let second = wire(execute(&api_key, MESSAGES, messages).await.unwrap()).await;
        assert_eq!(serde_json::from_str::<Value>(&second).unwrap()["stop_reason"], "end_turn");
        let (_, _, outgoing) = requests.try_recv().unwrap();
        assert_eq!(outgoing["input"][1]["call_id"], CALL_ID);
        assert_eq!(outgoing["input"][2]["type"], "function_call_output");
        assert_eq!(outgoing["input"][2]["call_id"], CALL_ID);
        assert!(requests.try_recv().is_err());
        server.abort();
    }

    #[tokio::test]
    async fn api_key_chat_keeps_the_native_request_and_limits() {
        let (address, mut requests, server) = upstream().await;
        let transport = ProviderTransport::new().unwrap();
        let mut model = provider(address).models.remove("selected").unwrap();
        model.api.protocols.as_mut().unwrap()[0].authentication = ProtocolAuthentication::Bearer {};
        model.capabilities.toolcall = true;
        let mut body = chat_request();
        body["max_completion_tokens"] = 128.into();
        let response = transport
            .execute_bound(
                &subscription_binding(),
                &model,
                &BoundCredential::api_key("fixture-api-key".into()).unwrap(),
                CHAT,
                body.to_string().as_bytes(),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(wire(response).await, WIRE);
        let (uri, headers, outgoing) = requests.try_recv().unwrap();
        assert_eq!(uri.to_string(), "/subscription/chat/completions");
        assert_eq!(headers["authorization"], "Bearer fixture-api-key");
        body["model"] = "subscription-model".into();
        assert_eq!(outgoing, body);
        assert!(requests.try_recv().is_err());
        server.abort();
    }

    #[tokio::test]
    async fn rejects_loss_and_revocation_before_http_and_keeps_a_truncated_stream_failed() {
        let (address, mut requests, server) = responses_api().await;
        let transport = ProviderTransport::new().unwrap();
        let bound = subscription_binding();
        let model = responses_model(address);
        let credential = BoundCredential::chatgpt("fixture-subscription").unwrap();
        let execute = |binding, model, path: &'static str, body: Value, cancel| {
            let (transport, credential) = (&transport, &credential);
            with_loopback_chatgpt(address, async move {
                transport
                    .execute_bound(
                        binding,
                        model,
                        credential,
                        path,
                        body.to_string().as_bytes(),
                        cancel,
                    )
                    .await
            })
        };
        let mut limited = chat_request();
        limited["max_completion_tokens"] = 128.into();
        let mut sampled = chat_request();
        sampled["top_p"] = json!(0.5);
        let mut signed = gemini_request();
        signed["contents"][0]["parts"][0]["thoughtSignature"] = "opaque".into();
        for (path, request) in [
            (MESSAGES, messages_request()),
            (CHAT, limited),
            (CHAT, sampled),
            (GEMINI, signed),
            ("/v1beta/generateContent", gemini_request()),
        ] {
            assert_eq!(
                execute(&bound, &model, path, request, CancellationToken::new()).await.unwrap_err(),
                StatusCode::UNPROCESSABLE_ENTITY
            );
        }

        let mut wrong_endpoint = model.clone();
        wrong_endpoint.api.url = format!("http://{address}/v1");
        assert_eq!(
            execute(&bound, &wrong_endpoint, CHAT, chat_request(), CancellationToken::new())
                .await
                .unwrap_err(),
            StatusCode::FORBIDDEN
        );

        let mut switched = chat_request();
        switched["model"] = "other".into();
        assert_eq!(
            execute(&bound, &model, CHAT, switched, CancellationToken::new()).await.unwrap_err(),
            StatusCode::FORBIDDEN
        );
        let replay = json!({"model":"selected","stream":true,"input":"continue",
            "previous_response_id":"resp_elsewhere"});
        assert_eq!(
            execute(&bound, &model, "/v1/responses", replay, CancellationToken::new())
                .await
                .unwrap_err(),
            StatusCode::UNPROCESSABLE_ENTITY
        );

        let mut revoked = bound.clone();
        revoked.revision = "revoked".into();
        assert_eq!(
            execute(&revoked, &model, CHAT, chat_request(), CancellationToken::new())
                .await
                .unwrap_err(),
            StatusCode::FORBIDDEN
        );

        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert_eq!(
            execute(&bound, &model, CHAT, chat_request(), cancelled).await.unwrap_err(),
            StatusCode::REQUEST_TIMEOUT
        );
        assert!(requests.try_recv().is_err());

        let mut interrupted = chat_request();
        interrupted["messages"][0]["content"] = "interrupt fixture".into();
        let response =
            execute(&bound, &model, CHAT, interrupted, CancellationToken::new()).await.unwrap();
        assert!(to_bytes(response.into_body(), 16 * 1024).await.is_err());
        assert_eq!(requests.try_recv().unwrap().0.to_string(), "/v1/responses");
        assert!(requests.try_recv().is_err());
        server.abort();
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn failed_pool_is_replaced_once_even_when_an_old_request_fails_late() {
    use std::sync::Arc;

    let transport = ProviderTransport::new().unwrap();
    let url = reqwest::Url::parse("https://example.com/v1/responses").unwrap();
    let old = transport.current_client(&url).unwrap();
    for local in ["http://127.0.0.1", "http://localhost", "http://[::1]"] {
        let client = transport.current_client(&reqwest::Url::parse(local).unwrap()).unwrap();
        assert!(!Arc::ptr_eq(&old, &client));
    }
    assert!(Arc::ptr_eq(&old, &transport.current_client(&url).unwrap()));
    transport.invalidate_client(&old);
    let fresh = transport.current_client(&url).unwrap();
    assert!(!Arc::ptr_eq(&old, &fresh));
    transport.invalidate_client(&old);
    assert!(Arc::ptr_eq(&fresh, &transport.current_client(&url).unwrap()));
}
