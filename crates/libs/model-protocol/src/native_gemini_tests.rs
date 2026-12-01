#[test]
fn cc_route_037_session_converter_remains_strict() {
    assert!(super::gemini::to_chat(&serde_json::json!({"contents":[],"unknown":true})).is_err());
}

#[test]
fn cc_route_037_native_gemini_expected_behavior() {
    use super::native_gemini::Request;
    for prefix in ["/v1beta", "/gemini/v1beta", "/gemini/v1"] {
        for (action, streaming) in [("generateContent", false), ("streamGenerateContent", true)] {
            let uri = format!("{prefix}/models/models/fixture:{action}").parse().unwrap();
            let request = Request::parse(&uri).unwrap();
            assert_eq!(request.model, "fixture");
            assert_eq!(request.streaming, streaming);
            let target = "https://fixture.invalid/v1/models/old:generateContent".parse().unwrap();
            let url = request.url(&target, "models/mapped").unwrap();
            assert_eq!(url.path(), format!("/v1/models/mapped:{action}"));
            assert_eq!(url.query(), streaming.then_some("alt=sse"));
        }
    }
    for uri in [
        "/v1/models/a:generateContent",
        "/v1beta/models/a:countTokens",
        "/v1beta/models/a:generateContent?alt=sse",
        "/v1beta/models/a:streamGenerateContent?key=bad",
        "/v1beta/models/a:streamGenerateContent?alt=sse&alt=json",
        "/v1beta/models/%2e%2e:generateContent",
        "/v1beta/models/a:generateContent/",
    ] {
        assert!(Request::parse(&uri.parse().unwrap()).is_none(), "{uri}");
    }
}

#[test]
fn model_connection_vertex_express_key_uses_google_publisher_path() {
    use super::endpoint_urls::{VERTEX_EXPRESS_GEMINI_BASE, gemini_url};

    let mut api = model_types::ApiInfo {
        id: "gemini-2.5-flash".into(),
        url: VERTEX_EXPRESS_GEMINI_BASE.into(),
        adapter: "google".into(),
        protocols: None,
    };
    for (streaming, suffix) in [
        (false, "generateContent"),
        (true, "streamGenerateContent?alt=sse"),
    ] {
        assert_eq!(
            gemini_url(&api, streaming).unwrap().as_str(),
            format!("{VERTEX_EXPRESS_GEMINI_BASE}/models/gemini-2.5-flash:{suffix}")
        );
    }
    api.url = "https://example.test/v1/publishers/google".into();
    assert!(gemini_url(&api, false).is_err());
    api.url = "https://generativelanguage.googleapis.com/v1beta".into();
    assert_eq!(
        gemini_url(&api, false).unwrap().path(),
        "/v1beta/models/gemini-2.5-flash:generateContent"
    );
}
