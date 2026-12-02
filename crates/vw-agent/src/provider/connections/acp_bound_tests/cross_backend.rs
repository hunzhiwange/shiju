use super::{Gateway, UpstreamStreamGuard};
use crate::model_relay::{RelayBinding, RelayIdentity, RelayServer, managed_model_backend};
use axum::{
    Json, Router,
    body::Body,
    extract::OriginalUri,
    http::{HeaderMap, Method, StatusCode},
    response::IntoResponse,
    routing::{get, post},
};
use model_protocols::ModelProtocol;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::task::AbortOnDropHandle;
use vw_api_transport::TenantScope;

const PROVIDER: &str = "fixture-cross-backend";
const MODEL: &str = "fixture-model";
const KEY: &str = "fixture-cross-backend-key";
const CHAT: &str = "/v1/chat/completions";
const DELTA: &str = "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture-model\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"bound reply\"},\"finish_reason\":null}]}\n\n";
const TERMINAL: &str = "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture-model\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";

pub async fn run() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let (requests, mut seen) = mpsc::unbounded_channel();
    let (closed, mut closed_streams) = mpsc::unbounded_channel();
    let upstream = Router::new()
        .route("/v1/models", get(|| async { Json(json!({"data":[{"id":MODEL}]})) }))
        .fallback(post(
            move |OriginalUri(uri): OriginalUri, headers: HeaderMap, Json(body): Json<Value>| {
                let requests = requests.clone();
                let closed = closed.clone();
                async move {
                    let expected_auth = format!("Bearer {KEY}");
                    let authenticated = headers
                        .get("authorization")
                        .is_some_and(|value| value.to_str().ok() == Some(expected_auth.as_str()))
                        && ["api-key", "x-api-key", "x-goog-api-key"]
                            .iter()
                            .all(|header| !headers.contains_key(*header));
                    let prompt = body["messages"]
                        .as_array()
                        .and_then(|messages| messages.last())
                        .and_then(|message| message["content"].as_str())
                        .unwrap_or("");
                    requests
                        .send((uri.path().to_owned(), authenticated, body["model"] == MODEL))
                        .unwrap();
                    let response = match prompt {
                        "cancel" => {
                            use futures_util::StreamExt;
                            let guard = UpstreamStreamGuard(closed);
                            let pending = futures_util::stream::poll_fn(move |_| {
                                let _until_closed = &guard;
                                std::task::Poll::Pending
                            });
                            Body::from_stream(
                                futures_util::stream::once(async {
                                    Ok::<_, std::convert::Infallible>(DELTA)
                                })
                                .chain(pending),
                            )
                        }
                        "truncated" => Body::from(DELTA),
                        _ => Body::from(format!("{DELTA}{TERMINAL}")),
                    };
                    ([("content-type", "text/event-stream")], response).into_response()
                }
            },
        ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_address = listener.local_addr().unwrap();
    let _upstream = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    }));
    let tenant = TenantScope::default();
    crate::config::update_global_for_tenant(&tenant, json!({
        "providers":{(PROVIDER):{"api":format!("http://{upstream_address}/v1"),
            "adapter":"openai-compatible","models":{(MODEL):{"name":"Fixture","status":"active"}}}}
    })).await.unwrap();
    let gateway = Gateway::start(tenant.clone()).await;
    let first = gateway.connect(PROVIDER, "api-key", json!({"key":KEY})).await;
    assert_eq!(gateway.select(&first.connection_id).await.0, StatusCode::OK);
    crate::session::ui_store::with_tenant_scope(
        tenant.clone(),
        agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
            Box::pin(async move {
                let model = crate::provider::provider::get_model_for_connection(
                    PROVIDER,
                    MODEL,
                    &first.connection_id,
                )
                .await
                .unwrap();
                let project = agent_project::instance::project().unwrap();
                let context = agent_project::instance::Context {
                    directory: agent_project::instance::directory(),
                    worktree: agent_project::instance::worktree(),
                    project,
                };
                let identity = RelayIdentity {
                    tenant,
                    project: context.project.id.clone(),
                    session: "fixture:opencode".into(),
                    provider: PROVIDER.into(),
                    model: MODEL.into(),
                    generation: 1,
                };
                let (deltas, mut text) = mpsc::unbounded_channel();
                crate::session::llm::stream(
                    super::super::base_stream_input(model.clone()),
                    move |event| {
                        if let super::super::StreamEvent::Delta(delta) = event {
                            deltas.send(delta).unwrap();
                        }
                    },
                )
                .await
                .expect("ordinary session must accept the selected bound model");
                assert_eq!(
                    std::iter::from_fn(|| text.try_recv().ok()).collect::<Vec<_>>().concat(),
                    "bound reply"
                );

                let mut wrong_project = identity.clone();
                wrong_project.project.push_str("-other");
                assert_eq!(
                    managed_model_backend(&model, &wrong_project, Some(ModelProtocol::Chat))
                        .await
                        .err(),
                    Some(StatusCode::FORBIDDEN)
                );
                let mut wrong_endpoint = model.clone();
                wrong_endpoint.api.url = format!("http://{upstream_address}/other/v1");
                assert_eq!(
                    managed_model_backend(&wrong_endpoint, &identity, Some(ModelProtocol::Chat))
                        .await
                        .err(),
                    Some(StatusCode::CONFLICT)
                );
                let mut wrong_connection = model.clone();
                wrong_connection.capabilities.catalog_execution.as_mut().unwrap()
                    .connection.as_mut().unwrap().id = uuid::Uuid::new_v4().to_string();
                assert_eq!(
                    managed_model_backend(&wrong_connection, &identity, Some(ModelProtocol::Chat))
                        .await.err(),
                    Some(StatusCode::CONFLICT)
                );
                let binding = RelayBinding::new(identity.clone(), Duration::from_secs(90)).unwrap();
                let backend = managed_model_backend(&model, &identity, Some(ModelProtocol::Chat))
                    .await
                    .unwrap();
                let relay =
                    RelayServer::start_model(binding.clone(), backend, context).await.unwrap();
                let client = reqwest::Client::builder()
                    .no_proxy()
                    .timeout(super::super::TIMEOUT)
                    .build()
                    .unwrap();
                let request = |path: &str, model: &str, prompt: &str| {
                    client
                        .post(format!("http://{}{path}", relay.address()))
                        .bearer_auth(binding.bearer_token())
                        .json(&json!({"model":model,"stream":true,
                            "messages":[{"role":"user","content":prompt}]}))
                };
                for path in ["/v1/messages", "/v1/responses"] {
                    assert_eq!(
                        request(path, MODEL, "wrong protocol").send().await.unwrap().status(),
                        StatusCode::FORBIDDEN
                    );
                }
                let gemini = client.post(format!(
                    "http://{}/v1beta/models/{MODEL}:generateContent", relay.address()
                ))
                .bearer_auth(binding.bearer_token())
                .json(&json!({"contents":[{"role":"user","parts":[{"text":"wrong protocol"}]}]}))
                .send().await.unwrap();
                assert_eq!(gemini.status(), StatusCode::FORBIDDEN);
                assert_eq!(
                    request(CHAT, "other-model", "wrong model").send().await.unwrap().status(),
                    StatusCode::FORBIDDEN
                );
                assert_eq!(seen.try_recv().unwrap(), (CHAT.into(), true, true));
                assert!(seen.try_recv().is_err(), "rejected request reached the upstream");

                let reply = request(CHAT, MODEL, "complete").send().await.unwrap();
                assert!(reply.status().is_success());
                assert_eq!(reply.text().await.unwrap(), format!("{DELTA}{TERMINAL}"));
                let truncated = request(CHAT, MODEL, "truncated").send().await;
                if let Ok(response) = truncated {
                    assert!(
                        !response.status().is_success() || response.bytes().await.is_err(),
                        "unterminated stream completed successfully"
                    );
                }
                let mut pending = request(CHAT, MODEL, "cancel").send().await.unwrap();
                assert!(pending.chunk().await.unwrap().is_some());
                for _ in 0..3 {
                    assert_eq!(seen.try_recv().unwrap(), (CHAT.into(), true, true));
                }
                assert!(seen.try_recv().is_err());

                let (status, rotated) = gateway.request(
                    Method::POST, "/provider/connections",
                    json!({"provider_id":PROVIDER,"method_id":"api-key","input":{"key":"fixture-rotated-key"}}),
                ).await;
                assert_eq!(status, StatusCode::OK);
                let model_types::ProviderConnectResult::Connected { connection } =
                    serde_json::from_value(rotated).unwrap()
                else {
                    panic!("rotation must update the API key connection");
                };
                assert_eq!(connection.connection_id, first.connection_id);
                assert_eq!(
                    request(CHAT, MODEL, "stale revision").send().await.unwrap().status(),
                    StatusCode::CONFLICT
                );
                assert!(crate::model_relay::start_connection_relay(&model, "fixture-ordinary")
                    .await.is_err());
                binding.revoke();
                tokio::time::timeout(super::super::TIMEOUT, closed_streams.recv())
                    .await
                    .unwrap()
                    .unwrap();

                let (status, removed) = gateway
                    .request(
                        Method::DELETE,
                        &format!("/provider/connections/{}", first.connection_id),
                        Value::Null,
                    )
                    .await;
                assert_eq!((status, removed), (StatusCode::OK, json!(true)));
                assert_eq!(
                    managed_model_backend(&model, &identity, Some(ModelProtocol::Chat)).await.err(),
                    Some(StatusCode::CONFLICT)
                );
                assert!(seen.try_recv().is_err(), "a rejected or revoked binding sent inference");
            })
        }),
    )
    .await
    .unwrap();
}
