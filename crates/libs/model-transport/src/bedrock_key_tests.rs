use axum::http::{StatusCode, header};
use model_protocols::{
    ModelProtocol, ProtocolAuthentication, ProtocolEndpoint, ProtocolModelScope,
};
use reqwest::Url;

use super::BoundCredential;

#[test]
fn model_connection_bedrock_key_transport_requires_the_bound_region_and_bearer() {
    let base = "https://bedrock-mantle.us-west-2.api.aws/v1";
    let operation = format!("{base}/chat/completions");
    let mut endpoint = ProtocolEndpoint {
        protocol: ModelProtocol::Chat,
        deployment: base.into(),
        url: operation.clone(),
        authentication: ProtocolAuthentication::Bearer {},
        models: ProtocolModelScope::Models { ids: vec!["openai.gpt-oss-120b".into()] },
        evidence: Vec::new(),
    };
    let key = BoundCredential::bedrock_key("fixture-bedrock-bearer".into(), base.into()).unwrap();
    let url = Url::parse(&operation).unwrap();
    let headers = key.headers(&endpoint, &url).unwrap();
    assert_eq!(headers[header::AUTHORIZATION], "Bearer fixture-bedrock-bearer");
    assert!(headers[header::AUTHORIZATION].is_sensitive());

    let east_url =
        Url::parse("https://bedrock-mantle.us-east-1.api.aws/v1/chat/completions").unwrap();
    assert_eq!(key.headers(&endpoint, &east_url).unwrap_err(), StatusCode::FORBIDDEN);
    endpoint.authentication = ProtocolAuthentication::AwsSigv4 {};
    assert_eq!(key.headers(&endpoint, &url).unwrap_err(), StatusCode::FORBIDDEN);
}
