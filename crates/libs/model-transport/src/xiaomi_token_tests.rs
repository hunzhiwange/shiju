use crate::credential::{BoundCredential, CredentialSource, credential};
use axum::http::{StatusCode, header};
use model_protocols::{
    ModelProtocol, ProtocolAuthentication, ProtocolEndpoint, ProtocolModelScope,
};

const REGIONS: [(&str, &str); 3] = [
    ("xiaomi-token-plan-cn", "https://token-plan-cn.xiaomimimo.com/v1"),
    ("xiaomi-token-plan-sgp", "https://token-plan-sgp.xiaomimimo.com/v1"),
    ("xiaomi-token-plan-ams", "https://token-plan-ams.xiaomimimo.com/v1"),
];
const PERSONAL: &str = "tp-personal-fixture";
const TEAM: &str = "ttp-team-fixture";

#[test]
fn model_connection_xiaomi_token_only_sends_credentials_to_the_selected_chat_endpoint() {
    for (provider, base) in REGIONS {
        for key in [PERSONAL, TEAM] {
            let bound = BoundCredential::xiaomi_token(key.into(), provider).unwrap();
            let source = CredentialSource::Bound(&bound);
            let mut endpoint = ProtocolEndpoint {
                protocol: ModelProtocol::Chat,
                url: format!("{base}/chat/completions"),
                deployment: base.into(),
                authentication: ProtocolAuthentication::Bearer {},
                models: ProtocolModelScope::Models { ids: vec!["mimo-v2.6-pro".into()] },
                evidence: Vec::new(),
            };
            let url = reqwest::Url::parse(&endpoint.url).unwrap();
            let headers = source.headers(&endpoint, &url).unwrap();
            assert_eq!(headers["api-key"], key);
            assert!(headers["api-key"].is_sensitive());
            assert!(!headers.contains_key(header::AUTHORIZATION));

            for target in REGIONS
                .into_iter()
                .filter(|(_, other)| *other != base)
                .map(|(_, other)| format!("{other}/chat/completions"))
                .chain([
                    "https://api.xiaomimimo.com/v1/chat/completions".into(),
                    format!("{base}/models"),
                    format!("{base}/chat/completions?override=true"),
                ])
            {
                endpoint.url = target;
                let url = reqwest::Url::parse(&endpoint.url).unwrap();
                assert_eq!(source.headers(&endpoint, &url).unwrap_err(), StatusCode::FORBIDDEN);
            }
        }
        for key in ["sk-ordinary-fixture", "tp-", "ttp-", "tp-whitespace fixture"] {
            assert!(matches!(
                BoundCredential::xiaomi_token(key.into(), provider),
                Err(StatusCode::UNAUTHORIZED)
            ));
        }
    }
}

#[test]
fn model_connection_xiaomi_token_legacy_pay_as_you_go_rejects_plan_keys() {
    let mut info = model_types::Info {
        id: "xiaomi".into(),
        source: model_types::ProviderSource::Config,
        name: "Xiaomi".into(),
        env: Vec::new(),
        key: None,
        options: Default::default(),
        models: Default::default(),
    };
    for key in [PERSONAL, TEAM] {
        info.key = Some(key.into());
        assert_eq!(credential(&info, None), Err(StatusCode::UNAUTHORIZED));
    }
    info.key = Some("sk-ordinary-fixture".into());
    assert_eq!(credential(&info, None).unwrap(), "sk-ordinary-fixture");
}
