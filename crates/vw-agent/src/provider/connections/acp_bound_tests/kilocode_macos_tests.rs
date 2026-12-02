use super::super::{Case, KEY};
use super::{TITLE_PROMPT, TitleRequests};
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::json;

#[test]
fn kilocode_title_requires_authenticated_chat_and_selected_model() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/acp-model-connections/macos/kilocode.json"
    )))
    .unwrap();
    let case: Case = serde_json::from_value(
        fixture["hosts"]["aarch64-apple-darwin"]["scenario"]["cases"][0].clone(),
    )
    .unwrap();
    let auxiliary = TitleRequests::default();
    let (mut request, _) = Request::post("/v1/chat/completions")
        .header("authorization", format!("Bearer {KEY}"))
        .body(Body::empty())
        .unwrap()
        .into_parts();
    let body = json!({
        "model": case.model,
        "messages": [
            {"role":"system","content":TITLE_PROMPT},
            {"role":"user","content":"Describe the synthetic session"}
        ],
        "stream":true
    });

    for (field, value) in [
        ("model", json!("different-model")),
        ("stream", json!(false)),
        ("messages", json!([{"role":"user","content":TITLE_PROMPT}])),
        ("tools", json!([{"type":"function","function":{"name":"glob"}}])),
    ] {
        let mut invalid = body.clone();
        invalid[field] = value;
        assert!(auxiliary.respond(&case, &request, &invalid).is_none(), "{field}");
    }
    let authorization = request.headers.remove("authorization").unwrap();
    assert!(auxiliary.respond(&case, &request, &body).is_none());
    request.headers.insert("authorization", authorization);
    let correct_uri = std::mem::replace(&mut request.uri, "/v1/responses".parse().unwrap());
    assert!(auxiliary.respond(&case, &request, &body).is_none());
    request.uri = correct_uri;
    assert_eq!(auxiliary.count(), 0);
    let response = auxiliary.respond(&case, &request, &body).unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    assert_eq!(auxiliary.count(), 1);
}
