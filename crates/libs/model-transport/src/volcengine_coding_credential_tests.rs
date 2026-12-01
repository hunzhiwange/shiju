use super::{BoundCredential, ModelProtocol, ProtocolAuthentication, ProtocolEndpoint};
use axum::http::{StatusCode, header};
use model_protocols::ProtocolModelScope;
use reqwest::Url;

#[test]
fn model_connection_volcengine_coding_checks_the_exact_chat_operation() {
    let credential = BoundCredential::volcengine_coding("fixture-ark-key".into()).unwrap();
    let mut endpoint = ProtocolEndpoint {
        protocol: ModelProtocol::Chat,
        url: "https://ark.cn-beijing.volces.com/api/coding/v3/chat/completions".into(),
        deployment: super::VOLCENGINE_CODING_BASE.into(),
        authentication: ProtocolAuthentication::Bearer {},
        models: ProtocolModelScope::Models { ids: vec!["doubao-seed-2.0-mini".into()] },
        evidence: vec![],
    };
    let url = Url::parse(&endpoint.url).unwrap();
    let headers = credential.headers(&endpoint, &url).unwrap();
    assert_eq!(headers[header::AUTHORIZATION], "Bearer fixture-ark-key");

    for rejected in [
        "https://ark.cn-beijing.volces.com/api/v3/chat/completions",
        "https://ark.cn-beijing.volces.com/api/coding/v1/messages",
        "https://example.invalid/api/coding/v3/chat/completions",
        "https://ark.cn-beijing.volces.com/api/coding/v3/chat/completions?extra=1",
    ] {
        assert_eq!(
            credential.headers(&endpoint, &Url::parse(rejected).unwrap()).unwrap_err(),
            StatusCode::FORBIDDEN,
            "{rejected}"
        );
    }
    endpoint.authentication = ProtocolAuthentication::ApiKeyHeader { name: "x-api-key".into() };
    assert_eq!(credential.headers(&endpoint, &url).unwrap_err(), StatusCode::FORBIDDEN);
}
