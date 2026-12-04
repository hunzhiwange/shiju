use super::*;
use serde_json::json;

fn provider() -> Info {
    let mut bundled = provider_model_cache::bundled_models("dashscope_media_fixture");
    let mut provider = model_state::from_models_dev_provider(bundled.remove("alibaba-cn").unwrap());
    provider.models.retain(|id, _| id == "qwen3-omni-flash");
    provider
}

#[tokio::test]
async fn connected_dashscope_exposes_native_models_omitted_by_chat_discovery() {
    let provider = provider();
    let model = &provider.models["qwen3-omni-flash"];
    assert_eq!(endpoint_type(model), Some("chat-completions"));
    let deployment = deployment(&provider, Some("fixture-key")).await.unwrap();
    let expected_deployment = deployment_id(&provider.id, &deployment.base);
    let config = json!({"models": {"qwen-image-3.0-pro": {"status": "disabled"}}});
    let mut routes = Vec::new();
    deployment.extend_routes(&provider, Some(&config), None, &mut routes);

    for (id, capability) in [
        ("qwen-image-3.0", Cap::ImageGeneration),
        ("wan2.6-t2v", Cap::VideoGeneration),
        ("cosyvoice-v3-flash", Cap::TextToSpeech),
        ("qwen3-asr-flash", Cap::FileAsr),
    ] {
        assert!(routes.iter().any(|route| {
            route.model.deployment_id == expected_deployment
                && route.model.model_id == id
                && route.capability == capability
        }));
    }
    assert!(!routes.iter().any(|route| route.model.model_id == "qwen-image-3.0-pro"));
}

#[tokio::test]
async fn native_dashscope_routes_require_a_matching_pay_as_you_go_deployment() {
    let mut provider = provider();
    assert!(deployment(&provider, None).await.is_none());
    assert!(deployment(&provider, Some("sk-sp-fixture")).await.is_none());
    provider.models.get_mut("qwen3-omni-flash").unwrap().api.url =
        "https://dashscope.aliyuncs.com.example.test/compatible-mode/v1".into();
    assert!(deployment(&provider, Some("fixture-key")).await.is_none());
}
