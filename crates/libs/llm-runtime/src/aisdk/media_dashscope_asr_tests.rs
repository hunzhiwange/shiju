use axum::{Json, Router, http::HeaderMap, routing::post};
use tokio_util::sync::CancellationToken;

use super::{MediaEndpoint, MediaFile, Value, header, json};
use crate::aisdk::media::{MediaProtocol, deployment_url};

#[tokio::test]
async fn dashscope_asr_uploads_inline_audio_to_the_selected_compatible_endpoint() {
    let app = Router::new().route(
        "/compatible-mode/v1/chat/completions",
        post(|headers: HeaderMap, Json(body): Json<Value>| async move {
            assert_eq!(headers[header::AUTHORIZATION], "Bearer fixture-private-key");
            assert_eq!(
                body,
                json!({
                    "model": "qwen3-asr-flash",
                    "stream": false,
                    "messages": [
                        { "role": "system", "content": "Product names" },
                        { "role": "user", "content": [{
                            "type": "input_audio",
                            "input_audio": { "data": "data:audio/wav;base64,YXVkaW8=" }
                        }] }
                    ]
                })
            );
            Json(json!({ "choices": [{
                "finish_reason": "stop", "message": { "content": "Fixture transcript" }
            }] }))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/compatible-mode/v1", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let endpoint = MediaEndpoint {
        protocol: MediaProtocol::DashScopeAsr,
        provider: "alibaba-cn".into(),
        model: "qwen3-asr-flash".into(),
        base: deployment_url(&base).unwrap(),
        path: "chat/completions".into(),
        bearer: "fixture-private-key".into(),
        video: Default::default(),
        voice: None,
        result_origin: None,
    };
    let file = MediaFile { mime: "audio/x-wav".into(), bytes: b"audio".to_vec() };
    let output = endpoint
        .execute(Some("Product names".into()), vec![file], &CancellationToken::new(), |_| {})
        .await;
    server.abort();
    let output = output.unwrap();
    assert_eq!(output.text.as_deref(), Some("Fixture transcript"));
    assert!(output.files.is_empty());
}
