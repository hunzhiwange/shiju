use model_protocols::{ModelProtocol, ProtocolEndpoint, ProtocolModelScope};
use reqwest::Url;

use super::{BoundCredential, StatusCode, azure_key::AzureKeyTarget};

#[test]
fn model_connection_azure_key_binds_header_to_resource_version_and_deployment() {
    let target =
        AzureKeyTarget::new(Url::parse("https://fixture.openai.azure.com").unwrap(), "2024-10-21")
            .unwrap();
    let protocol = ModelProtocol::Chat;
    let operation = target.operation(protocol, "Fixture-GPT").unwrap();
    let endpoint = ProtocolEndpoint {
        protocol,
        url: operation.to_string(),
        deployment: target.as_str().into(),
        authentication: AzureKeyTarget::authentication(protocol),
        models: ProtocolModelScope::Models { ids: vec!["Fixture-GPT".into()] },
        evidence: Vec::new(),
    };
    let key = BoundCredential::azure_key(target, "fixture-key".into()).unwrap();
    let headers = key.headers(&endpoint, &operation).unwrap();
    assert_eq!(headers["api-key"], "fixture-key");
    assert!(headers["api-key"].is_sensitive());
    assert!(!headers.contains_key("authorization"));
    for url in [
        "https://other.openai.azure.com/openai/deployments/Fixture-GPT/chat/completions?api-version=2024-10-21",
        "https://fixture.openai.azure.com/openai/deployments/Other/chat/completions?api-version=2024-10-21",
        "https://fixture.openai.azure.com/openai/deployments/Fixture-GPT/chat/completions?api-version=v1",
    ] {
        assert_eq!(
            key.headers(&endpoint, &Url::parse(url).unwrap()).unwrap_err(),
            StatusCode::FORBIDDEN
        );
    }
}

#[test]
fn model_connection_azure_key_supports_foundry_protocols_on_trusted_hosts() {
    let foundry = Url::parse("https://fixture.services.ai.azure.com").unwrap();
    let target = AzureKeyTarget::new(foundry.clone(), "v1").unwrap();
    assert_eq!(
        target.operation(ModelProtocol::Responses, "fixture").unwrap().as_str(),
        "https://fixture.services.ai.azure.com/openai/v1/responses?api-version=v1"
    );
    assert_eq!(
        target.operation(ModelProtocol::Messages, "fixture").unwrap().as_str(),
        "https://fixture.services.ai.azure.com/anthropic/v1/messages"
    );
    assert!(target.operation(ModelProtocol::Messages, "../proxy").is_none());
    assert!(AzureKeyTarget::new(foundry, "v1&x=y").is_none());
    for origin in [
        "http://fixture.openai.azure.com",
        "https://fixture.openai.azure.com.example.invalid",
        "https://fixture.other.openai.azure.com",
        "https://user@fixture.openai.azure.com",
    ] {
        assert!(AzureKeyTarget::new(Url::parse(origin).unwrap(), "v1").is_none());
    }
}
