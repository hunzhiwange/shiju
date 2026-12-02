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

    // The same provider still has a billing credential in the legacy path.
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
            "/v1/chat/completions",
            body.to_string().as_bytes(),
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
    let bound = ConnectionRelayIdentity {
        relay: identity(),
        connection_id: "subscription".into(),
        revision: "selection-a".into(),
    };
    let credential = BoundCredential::chatgpt("fixture-subscription").unwrap();
    let transport = ProviderTransport::new().unwrap();
    let success = br#"{"model":"selected","input":[{"type":"message","role":"system","content":"instruction"}],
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
    assert_eq!(outgoing["store"], false);
    assert_eq!(outgoing["stream"], true);
    assert!(outgoing.get("temperature").is_none());
    let tool = &outgoing["tools"][0]["tools"][0];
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
