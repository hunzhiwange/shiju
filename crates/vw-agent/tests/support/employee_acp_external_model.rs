use std::sync::atomic::{AtomicUsize, Ordering};

use super::{
    ALICE, Arc, Chat, Gateway, Json, Router, State, StatusCode, Uuid, Value, events, json,
};

const PROVIDER: &str = "fixture-employee-external";
const MODEL: &str = "fixture-external-model";

pub(super) async fn assert_external_model_cleared(chat: &Chat, gateway: &Gateway, session: &str) {
    let requests = Arc::new(AtomicUsize::new(0));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let provider_url = format!("http://{}/v1", listener.local_addr().unwrap());
    let router = Router::new()
        .route("/v1/models", axum::routing::get(|| async { Json(json!({"data":[{"id":MODEL}]})) }))
        .fallback(|State(requests): State<Arc<AtomicUsize>>| async move {
            requests.fetch_add(1, Ordering::Relaxed);
            StatusCode::BAD_REQUEST
        })
        .with_state(requests.clone());
    let upstream = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let base = &gateway.base;
    Chat::auth(chat.client.patch(format!("{base}/v1/global/config")), ALICE)
        .json(&json!({"providers":{(PROVIDER):{
            "api":provider_url,
            "adapter":"openai-compatible",
            "models":{(MODEL):{"name":"Fixture external model","tool_call":true,"status":"active"}}
        }}}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let connection: Value =
        Chat::auth(chat.client.post(format!("{base}/v1/provider/connections")), ALICE)
            .json(&json!({
                "provider_id":PROVIDER,
                "method_id":"api-key",
                "input":{"key":"fixture-employee-external-key"}
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
    let id =
        connection["connection"]["connection_id"].as_str().expect("external fixture connection");
    let selected: Value =
        Chat::auth(chat.client.post(format!("{base}/v1/provider/connections/{id}/select")), ALICE)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
    assert_eq!(selected["connection_id"], id);
    assert_eq!(selected["selected"], true);
    let providers: Value = Chat::auth(chat.client.get(format!("{base}/v1/provider")), ALICE)
        .query(&[("directory", chat.directory.to_str().unwrap())])
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(providers["connected"].as_array().unwrap().iter().any(|id| id == PROVIDER));
    assert!(
        providers["all"].as_array().unwrap().iter().any(|provider| {
            provider["id"] == PROVIDER && provider["models"].get(MODEL).is_some()
        })
    );

    let response = Chat::auth(chat.client.post(format!("{base}/v1/chat/stream")), ALICE)
        .query(&[("directory", chat.directory.to_str().unwrap())])
        .header("x-vw-stream-request-id", Uuid::new_v4().to_string())
        .json(&json!({
            "session_id":session,
            "messages":[{"role":"user","content":"external-model-control"}],
            "model":format!("{PROVIDER}/{MODEL}"),
            "acp_model_source":"session_model"
        }))
        .send()
        .await
        .unwrap();
    let (continued, events) = events(response).await;
    assert_eq!(continued, session);
    assert!(events.iter().any(|event| event["type"] == "chat.done"));
    assert!(!events.iter().any(|event| event["type"] == "chat.error"));
    let reply: String = events
        .iter()
        .filter(|event| event["type"] == "chat.delta")
        .map(|event| event["delta"].as_str().unwrap())
        .collect();
    assert_eq!(reply, "answer external-model-control");
    assert_eq!(requests.load(Ordering::Relaxed), 0, "external upstream received a request");
    upstream.abort();
}
