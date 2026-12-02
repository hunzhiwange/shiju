use super::{Case, TitleRequests, Value, json};

#[test]
fn vibe_title_requires_the_bound_chat_endpoint_model_and_credential() {
    let fixture: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/acp-model-connections/macos/vibe.json"
    )))
    .unwrap();
    let case: Case = serde_json::from_value(
        fixture["hosts"]["aarch64-apple-darwin"]["scenario"]["cases"][0].clone(),
    )
    .unwrap();
    let titles = TitleRequests::default();
    let (mut request, _) =
        axum::http::Request::post("/v1/chat/completions").body(()).unwrap().into_parts();
    let mut body = json!({"model":"fixture-vibe-chat","messages":[
        {"role":"system","content":"You name coding-agent sessions so the user can find one"},
        {"role":"user","content":"Fixture transcript"}
    ]});
    assert!(titles.respond(&case, &request, &body).is_none());

    request
        .headers
        .insert("authorization", format!("Bearer {}", super::super::KEY).parse().unwrap());
    assert!(titles.respond(&case, &request, &body).is_some());
    body["stream"] = true.into();
    assert!(titles.respond(&case, &request, &body).is_some());

    body["model"] = "different-model".into();
    assert!(titles.respond(&case, &request, &body).is_none());
    body["model"] = "fixture-vibe-chat".into();
    request.uri = "/v1/responses".parse().unwrap();
    assert!(titles.respond(&case, &request, &body).is_none());
    assert_eq!(titles.count(), 2);
}
