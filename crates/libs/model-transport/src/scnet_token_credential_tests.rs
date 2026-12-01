use super::{
    BoundCredential, ModelProtocol, ProtocolAuthentication, ProtocolEndpoint, SCNET_TOKEN_BASE,
};
use axum::http::{StatusCode, header};
use model_protocols::ProtocolModelScope;
use reqwest::Url;

#[test]
fn model_connection_scnet_token_only_authorizes_the_fixed_chat_operation() {
    for key in ["sk-general-fixture", "sk-tp-", "sk-tp-with space"] {
        assert_eq!(BoundCredential::scnet_token(key.into()).err(), Some(StatusCode::UNAUTHORIZED));
    }

    let credential = BoundCredential::scnet_token("sk-tp-fixture".into()).unwrap();
    let mut endpoint = ProtocolEndpoint {
        protocol: ModelProtocol::Chat,
        url: format!("{SCNET_TOKEN_BASE}/chat/completions"),
        deployment: SCNET_TOKEN_BASE.into(),
        authentication: ProtocolAuthentication::Bearer {},
        models: ProtocolModelScope::Models { ids: vec!["DeepSeek-V4-Flash".into()] },
        evidence: vec![],
    };
    let url = Url::parse(&endpoint.url).unwrap();
    let headers = credential.headers(&endpoint, &url).unwrap();
    assert_eq!(headers[header::AUTHORIZATION], "Bearer sk-tp-fixture");

    for rejected in [
        "https://api.scnet.cn/api/llm/v1/responses",
        "https://api.scnet.cn/api/llm/v1/chat/completions?extra=1",
        "https://example.invalid/api/llm/v1/chat/completions",
    ] {
        assert_eq!(
            credential.headers(&endpoint, &Url::parse(rejected).unwrap()).unwrap_err(),
            StatusCode::FORBIDDEN
        );
    }
    endpoint.authentication = ProtocolAuthentication::ApiKeyHeader { name: "x-api-key".into() };
    assert_eq!(credential.headers(&endpoint, &url).unwrap_err(), StatusCode::FORBIDDEN);
}
