use super::super::{Expected, KEY, Phase, validate_cases};
use super::*;
use axum::http::Request;

#[test]
fn opencode_macos_title_uses_the_selected_responses_route_and_credential() {
    let fixture: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/acp-model-connections/macos/opencode.json"
    )))
    .unwrap();
    let apple: Vec<Case> = serde_json::from_value(
        fixture["hosts"]["aarch64-apple-darwin"]["scenario"]["cases"].clone(),
    )
    .unwrap();
    let intel: Vec<Case> = serde_json::from_value(
        fixture["hosts"]["x86_64-apple-darwin"]["scenario"]["cases"].clone(),
    )
    .unwrap();
    validate_cases(&apple).unwrap();
    validate_cases(&intel).unwrap();
    assert!(
        intel
            .iter()
            .all(|case| matches!(&case.expected, Expected::Reject { phase: Phase::Selection, .. }))
    );

    for (case, authorization) in
        [(&apple[0], format!("Bearer {KEY}")), (&apple[1], "Bearer fixture-rotated".into())]
    {
        let (mut request, ()) = Request::post("/v1/responses")
            .header("authorization", authorization)
            .body(())
            .unwrap()
            .into_parts();
        let body = json!({"model":case.model,"stream":true,"store":false,"input":[
            {"type":"message","role":"user","content":[
                {"type":"input_text","text":"Generate a title for this conversation:\n"}
            ]}
        ]});
        let titles = TitleRequests::default();
        assert!(titles.respond(case, &request, &body).is_some());
        request.uri = "/v1/chat/completions".parse().unwrap();
        assert!(titles.respond(case, &request, &body).is_none());
        request.uri = "/v1/responses".parse().unwrap();
        request.headers.insert("api-key", "unexpected".parse().unwrap());
        assert!(titles.respond(case, &request, &body).is_none());
        request.headers.remove("api-key");
        let mut wrong_model = body.clone();
        wrong_model["model"] = "other-model".into();
        assert!(titles.respond(case, &request, &wrong_model).is_none());
        let mut main = body;
        main["input"][0]["content"][0]["text"] = "Run the native workspace probe.".into();
        assert!(titles.respond(case, &request, &main).is_none());
        assert_eq!(titles.count(), 1);
    }
}
