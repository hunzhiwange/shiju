use super::{provider, subscription_binding};
use crate::{
    credential::{BoundCredential, TENCENT_TOKEN_CHINA_BASE, TENCENT_TOKEN_INTL_BASE},
    provider_transport::{ProviderTransport, with_loopback_tencent_token},
};
use axum::{
    Json, Router,
    body::to_bytes,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::post,
};
use serde_json::{Value, json};
use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};

#[tokio::test]
async fn model_connection_tencent_token_transport() {
    const KEY: &str = "sk-tp-fixture";
    const MODEL: &str = "hy4-flash";
    let (record, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let upstream = Router::new().route(
        "/plan/v3/chat/completions",
        post(move |headers: HeaderMap, Json(body): Json<Value>| {
            let record = record.clone();
            async move {
                let limit = body["max_tokens"].as_u64().unwrap();
                record.send((headers, body)).unwrap();
                if limit == 10 {
                    (
                        [("content-type", "text/event-stream")],
                        concat!(
                            "data: {\"id\":\"fixture\",\"model\":\"hy4-flash\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"token fixture\"},\"finish_reason\":null}]}\n\n",
                            "data: {\"id\":\"fixture\",\"model\":\"hy4-flash\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                            "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"model\":\"hy4-flash\",\"choices\":[],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1,\"total_tokens\":2}}\n\n",
                            "data: [DONE]\n\n"
                        ),
                    )
                        .into_response()
                } else {
                    (StatusCode::FORBIDDEN, Json(json!({"error":{"code":"20097"}}))).into_response()
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let _upstream = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    }));
    let binding = subscription_binding();
    let transport = ProviderTransport::new().unwrap();

    for (base, other) in [
        (TENCENT_TOKEN_CHINA_BASE, TENCENT_TOKEN_INTL_BASE),
        (TENCENT_TOKEN_INTL_BASE, TENCENT_TOKEN_CHINA_BASE),
    ] {
        let mut model = provider(address).models.remove("selected").unwrap();
        model.api.id = MODEL.into();
        model.api.url = base.into();
        model.api.protocols = None;
        let credential = BoundCredential::tencent_token(KEY.into(), base).unwrap();
        let execute = |model: model_types::Model, limit| {
            let (transport, binding, credential) = (&transport, &binding, &credential);
            async move {
                let body = json!({
                    "model":"selected", "messages":[{"role":"user","content":"hello"}],
                    "max_tokens":limit, "stream":true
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
        with_loopback_tencent_token(base, address, async {
            let response = execute(model.clone(), 10).await.unwrap();
            let stream = to_bytes(response.into_body(), 8192).await.unwrap();
            let stream = std::str::from_utf8(&stream).unwrap();
            for event in ["content_block_delta", "token fixture", "message_stop"] {
                assert!(stream.contains(event), "{stream}");
            }
            assert_eq!(
                execute(model.clone(), 11).await.unwrap_err(),
                StatusCode::TOO_MANY_REQUESTS
            );
            for wrong_base in [
                other,
                "https://tokenhub.tencentmaas.com/v1",
                "https://api.lkeap.cloud.tencent.com/coding/v3",
                "https://other.invalid/plan/v3",
            ] {
                let mut wrong = model.clone();
                wrong.api.url = wrong_base.into();
                assert_eq!(execute(wrong, 10).await.unwrap_err(), StatusCode::FORBIDDEN);
            }
        })
        .await;
        for limit in 10..=11 {
            let (headers, request) = requests.try_recv().unwrap();
            assert_eq!(headers["authorization"], format!("Bearer {KEY}"));
            assert!(!headers.contains_key("x-api-key"));
            assert_eq!(request["model"], MODEL);
            assert_eq!(request["max_tokens"], limit);
            assert_eq!(request["stream_options"]["include_usage"], true);
        }
        assert!(requests.try_recv().is_err());
    }
}
