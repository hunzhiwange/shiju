use super::{provider, subscription_binding};
use crate::{
    credential::BoundCredential,
    provider_transport::{ProviderTransport, with_loopback_tencent_coding},
    tencent_coding::BASE,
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
async fn model_connection_tencent_coding_transport() {
    let (record, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let upstream = Router::new().route(
        "/coding/v3/chat/completions",
        post(move |headers: HeaderMap, Json(body): Json<Value>| {
            let record = record.clone();
            async move {
                let limit = body["max_tokens"].as_u64().unwrap();
                record.send((headers, body)).unwrap();
                match limit {
                    10 => (
                        [("content-type", "text/event-stream")],
                        concat!(
                            "data: {\"id\":\"test\",\"model\":\"tc-code-latest\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"coding fixture\"},\"finish_reason\":null}]}\n\n",
                            "data: {\"id\":\"test\",\"model\":\"tc-code-latest\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                            "data: {\"id\":\"test\",\"model\":\"tc-code-latest\",\"choices\":[],\"usage\":{\"prompt_tokens\":2,\"completion_tokens\":3,\"total_tokens\":5}}\n\n",
                            "data: [DONE]\n\n"
                        ),
                    )
                        .into_response(),
                    11 => (StatusCode::FORBIDDEN, Json(json!({"error":{"code":20097}})))
                        .into_response(),
                    12 => (StatusCode::BAD_REQUEST, Json(json!({"error":{"code":"20033"}})))
                        .into_response(),
                    13 => (StatusCode::UNAUTHORIZED, "unauthorized").into_response(),
                    14 => (StatusCode::BAD_REQUEST, Json(json!({"code":20059}))).into_response(),
                    _ => unreachable!(),
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let _upstream = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    }));

    assert!(matches!(
        BoundCredential::tencent_coding("sk-tp-fixture".into()),
        Err(StatusCode::UNAUTHORIZED)
    ));
    let mut model = provider(address).models.remove("selected").unwrap();
    model.api.id = "tc-code-latest".into();
    model.api.url = BASE.into();
    model.api.protocols = None;
    let binding = subscription_binding();
    let credential = BoundCredential::tencent_coding("sk-sp-fixture".into()).unwrap();
    let transport = ProviderTransport::new().unwrap();

    let execute = |model: model_types::Model, limit| {
        let (transport, binding, credential) = (&transport, &binding, &credential);
        async move {
            let body = json!({
                "model": "selected",
                "messages": [{"role":"user","content":"hello"}],
                "max_tokens": limit,
                "stream": true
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
    with_loopback_tencent_coding(address, async {
        let response = execute(model.clone(), 10).await.unwrap();
        let stream = to_bytes(response.into_body(), 8192).await.unwrap();
        let stream = std::str::from_utf8(&stream).unwrap();
        assert!(stream.contains("coding fixture") && stream.contains("message_stop"), "{stream}");
        for (limit, expected) in [
            (11, StatusCode::TOO_MANY_REQUESTS),
            (12, StatusCode::FORBIDDEN),
            (13, StatusCode::UNAUTHORIZED),
            (14, StatusCode::PAYLOAD_TOO_LARGE),
        ] {
            assert_eq!(execute(model.clone(), limit).await.unwrap_err(), expected);
        }
        for wrong_base in
            ["https://api.lkeap.cloud.tencent.com/plan/v3", "https://other.invalid/coding/v3"]
        {
            let mut untrusted = model.clone();
            untrusted.api.url = wrong_base.into();
            assert_eq!(execute(untrusted, 10).await.unwrap_err(), StatusCode::FORBIDDEN);
        }
    })
    .await;

    for limit in 10..=14 {
        let (headers, request) = requests.try_recv().unwrap();
        assert_eq!(headers["authorization"], "Bearer sk-sp-fixture");
        assert!(!headers.contains_key("x-api-key"));
        assert_eq!(request["model"], "tc-code-latest");
        assert_eq!(request["max_tokens"], limit);
        assert_eq!(request["stream_options"]["include_usage"], true);
    }
    assert!(requests.try_recv().is_err());
}
