use super::*;

#[test]
fn provider_list_response_serializes_public_contract() {
    let response = ProviderListResponse {
        all: Vec::new(),
        default: HashMap::from([("openai".to_string(), "gpt-test".to_string())]),
        default_model: None,
        connected: vec!["openai".to_string()],
    };

    assert_eq!(
        serde_json::to_value(response).expect("provider response should serialize"),
        serde_json::json!({
            "all": [],
            "default": {"openai": "gpt-test"},
            "connected": ["openai"]
        })
    );
}
