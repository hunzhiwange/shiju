use super::*;
use model_protocols::ProtocolModelScope;
use reqwest::Url;

#[test]
fn model_connection_alibaba_token_bound_key_stays_at_the_selected_chat_endpoint() {
    const INTERNATIONAL: &str =
        "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1";
    const CHINA: &str = "https://token-plan.cn-beijing.maas.aliyuncs.com/compatible-mode/v1";
    const KEY: &str = "sk-sp-fixture";

    for (base, other_region) in [(INTERNATIONAL, CHINA), (CHINA, INTERNATIONAL)] {
        let credential = BoundCredential::alibaba_token(KEY.into(), base).unwrap();
        let mut endpoint = ProtocolEndpoint {
            protocol: ModelProtocol::Chat,
            url: format!("{base}/chat/completions"),
            deployment: base.into(),
            authentication: ProtocolAuthentication::Bearer {},
            models: ProtocolModelScope::Models { ids: vec!["glm-5".into()] },
            evidence: Vec::new(),
        };
        let url = Url::parse(&endpoint.url).unwrap();
        let headers = credential.headers(&endpoint, &url).unwrap();
        assert_eq!(headers[header::AUTHORIZATION], format!("Bearer {KEY}"));
        assert!(headers[header::AUTHORIZATION].is_sensitive());

        for target in [
            format!("{other_region}/chat/completions"),
            format!("{base}/models"),
            format!("{base}/chat/completions?override=true"),
            "https://coding.dashscope.aliyuncs.com/v1/chat/completions".into(),
        ] {
            endpoint.url = target;
            let url = Url::parse(&endpoint.url).unwrap();
            assert_eq!(credential.headers(&endpoint, &url).unwrap_err(), StatusCode::FORBIDDEN);
        }
    }
}
