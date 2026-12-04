use axum::{
    Json, Router,
    body::Bytes,
    http::{HeaderMap, header},
    routing::{get, post},
};
use serde_json::Value;

use crate::aisdk::media::{MediaProtocol, deployment_url};

use super::*;

#[tokio::test]
async fn dashscope_video_submits_to_the_native_endpoint_and_downloads_without_a_bearer() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let result_url = format!("{base}/fixture.mp4?signature=temporary");
    let app = Router::new()
        .route(
            "/api/v1/services/aigc/video-generation/video-synthesis",
            post(move |headers: HeaderMap, Json(body): Json<Value>| async move {
                assert_eq!(headers[header::AUTHORIZATION], "Bearer fixture-private-key");
                assert_eq!(headers["x-dashscope-async"], "enable");
                assert_eq!(body, json!({"model":"wan2.6-t2v", "input":{"prompt":"A lake"}}));
                Json(json!({"output": {
                    "task_id": "fixture-video",
                    "task_status": "SUCCEEDED",
                    "video_url": result_url,
                }}))
            }),
        )
        .route(
            "/fixture.mp4",
            get(|headers: HeaderMap| async move {
                assert!(!headers.contains_key(header::AUTHORIZATION));
                ([(header::CONTENT_TYPE, "video/mp4")], Bytes::from_static(b"fixture-video"))
            }),
        );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let endpoint = MediaEndpoint {
        protocol: MediaProtocol::DashScopeVideo,
        provider: "alibaba-cn".into(),
        model: "wan2.6-t2v".into(),
        base: deployment_url(&base).unwrap(),
        path: "api/v1/services/aigc/video-generation/video-synthesis".into(),
        bearer: "fixture-private-key".into(),
        video: Default::default(),
        voice: None,
        result_origin: None,
    };
    let output = endpoint
        .execute(Some("A lake".into()), Vec::new(), &CancellationToken::new(), |_| {})
        .await;
    server.abort();
    let output = output.unwrap();
    let [file] = output.files.as_slice() else { panic!("expected one video") };
    assert_eq!(file.mime, "video/mp4");
    assert_eq!(file.bytes, b"fixture-video");
}

#[test]
fn dashscope_video_restricts_task_paths_and_result_origins() {
    let base = Url::parse("https://dashscope.aliyuncs.com/").unwrap();
    let id = "961cad06-d5d7-4f92-b988-d4e964385167";
    assert!(valid_task_id(id));
    let task = append_path(&base, ["api", "v1", "tasks", id]).unwrap();
    assert_eq!(task.path(), format!("/api/v1/tasks/{id}"));
    assert_eq!(
        append_path(&task, ["cancel"]).unwrap().path(),
        format!("/api/v1/tasks/{id}/cancel")
    );
    for id in ["", "../video", "task/other", "task%2fother", "task?key=fixture"] {
        assert!(!valid_task_id(id));
    }

    for url in [
        "https://dashscope-result-sh.oss-accelerate.aliyuncs.com/test.mp4?signature=fixture",
        "https://dashscope-result-bj.oss-cn-beijing.aliyuncs.com/test.mp4",
    ] {
        assert!(is_video_result_origin(&Url::parse(url).unwrap()));
    }
    for url in [
        "http://dashscope-result-sh.oss-accelerate.aliyuncs.com/test.mp4",
        "https://dashscope-result-sh.oss-accelerate.aliyuncs.com:8443/test.mp4",
        "https://dashscope-result-sh.oss-accelerate.aliyuncs.com.evil.test/test.mp4",
        "https://unrelated.oss-accelerate.aliyuncs.com/test.mp4",
    ] {
        assert!(!is_video_result_origin(&Url::parse(url).unwrap()));
    }
}
