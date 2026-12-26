use std::collections::HashMap;
use serde_json::json;
use agent_auth as auth;
use model_types as provider;
use message_types as message;
use super::*;
fn test_model(provider_id: &str) -> provider::Model {
    serde_json::from_value(json!({
        "id": "gpt-5-mini",
        "providerID": provider_id,
        "api": {
            "id": "gpt-5-mini",
            "url": "http://localhost",
            "adapter": "openai-compatible"
        },
        "name": "gpt-5-mini",
        "family": null,
        "capabilities": {
            "temperature": true,
            "reasoning": true,
            "attachment": false,
            "toolcall": true,
            "input": {
                "text": true,
                "audio": false,
                "image": false,
                "video": false,
                "pdf": false
            },
            "output": {
                "text": true,
                "audio": false,
                "image": false,
                "video": false,
                "pdf": false
            },
            "interleaved": false
        },
        "cost": {
            "input": 0.0,
            "output": 0.0,
            "cache": {
                "read": 0.0,
                "write": 0.0
            },
            "experimental_over_200k": null
        },
        "limit": {
            "context": 8192,
            "input": null,
            "output": 4096
        },
        "status": "active",
        "options": {},
        "headers": {},
        "release_date": "2026-01-01",
        "variants": {}
    }))
    .expect("test model should deserialize")
}

fn test_provider(key: Option<&str>) -> provider::Info {
    provider::Info {
        id: "github-copilot".to_string(),
        name: "GitHub Copilot".to_string(),
        source: provider::ProviderSource::Api,
        env: Vec::new(),
        key: key.map(ToString::to_string),
        options: HashMap::new(),
        models: HashMap::new(),
    }
}

#[test]
fn close_client_after_request_option_defaults_to_false() {
    assert!(!parse_close_client_after_request(&json!({})).expect("missing option should parse"));
}

#[test]
fn close_client_after_request_option_treats_non_object_as_missing() {
    assert!(!parse_close_client_after_request(&json!(null)).expect("null should use the default"));
    assert!(!parse_close_client_after_request(&json!([])).expect("array should use the default"));
}

#[test]
fn close_client_after_request_option_accepts_boolean_only() {
    assert!(
        parse_close_client_after_request(&json!({"acp_close_client_after_request": true}))
            .expect("boolean option should parse")
    );
    assert!(
        parse_close_client_after_request(&json!({"acp_close_client_after_request": "true"}))
            .is_err()
    );
}

#[test]
fn close_client_after_request_option_accepts_explicit_false() {
    assert!(
        !parse_close_client_after_request(&json!({"acp_close_client_after_request": false}))
            .expect("false should remain disabled")
    );
}

#[test]
fn close_client_after_request_option_reports_non_boolean_error() {
    let error = parse_close_client_after_request(&json!({
        "acp_close_client_after_request": 1
    }))
    .expect_err("numeric option should be rejected");

    match error {
        Error::Api(message::AssistantError::Unknown {
            message,
        }) => assert_eq!(
            message,
            "acp option error: acp_close_client_after_request must be a boolean"
        ),
        other => panic!("expected ACP option error, got {other:?}"),
    }
}

#[test]
fn close_client_after_request_option_rejects_explicit_null() {
    let error = parse_close_client_after_request(&json!({
        "acp_close_client_after_request": null
    }))
    .expect_err("explicit null must not silently use the default");

    match error {
        Error::Api(message::AssistantError::Unknown {
            message,
        }) => assert_eq!(
            message,
            "acp option error: acp_close_client_after_request must be a boolean"
        ),
        other => panic!("expected ACP option error, got {other:?}"),
    }
}

fn bound_model(provider_id: &str, adapter: &str) -> provider::Model {
    let mut model = test_model(provider_id);
    model.api.url = "http://127.0.0.1:3210/v1".into();
    model.api.adapter = adapter.into();
    model.capabilities.catalog_execution = Some(provider::CatalogExecutionCapabilities {
        input: None,
        tool_calls_unsupported: false,
        connection: Some(provider::ModelConnectionRef {
            id: "selected-connection".into(),
            revision: "selected-revision".into(),
        }),
    });
    model
}

fn bound_provider(model: &provider::Model) -> provider::Info {
    let mut info = test_provider(None);
    info.id = model.provider_id.clone();
    info.models.insert(model.id.clone(), model.clone());
    info
}

#[test]
fn managed_acp_bound_connection_admission_checks_native_protocol() {
    use crate::prompt::{acp_connection_protocol, validate_acp_model_connection};
    use model_protocols::ModelProtocol::{Chat, Gemini, Messages, Responses};

    for (agent, adapter, expected) in [
        ("claude", "anthropic", Messages),
        ("copilot", "openai-responses", Responses),
        ("kiro", "openai-responses", Responses),
        ("glm-acp-agent", "openai-compatible", Chat),
        ("gemini", "google", Gemini),
    ] {
        let model = bound_model("bound-provider", adapter);
        assert_eq!(acp_connection_protocol(&model, agent), Ok(expected));
    }
    let mut copilot_account = bound_model("openai", "openai-responses");
    copilot_account.id = "gpt-6.2-sol".into();
    copilot_account.api.id = copilot_account.id.clone();
    copilot_account.api.url = "https://chatgpt.com/backend-api/codex".into();
    copilot_account.capabilities.temperature = false;
    assert_eq!(acp_connection_protocol(&copilot_account, "copilot"), Ok(Responses));
    assert_eq!(acp_connection_protocol(&copilot_account, "pi"), Ok(Responses));
    assert_eq!(acp_connection_protocol(&copilot_account, "vibe"), Ok(Responses));
    assert_eq!(acp_connection_protocol(&copilot_account, "cursor"), Ok(Chat));
    assert!(acp_connection_protocol(&copilot_account, "goose").is_err());
    copilot_account.api.url = "https://example.invalid/v1/responses".into();
    assert!(acp_connection_protocol(&copilot_account, "cursor").is_err());

    let mut model = bound_model("bound-provider", "anthropic");
    let mut info = bound_provider(&model);
    let supported = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    assert_eq!(validate_acp_model_connection(&model, Some("claude")).is_ok(), supported);
    assert_eq!(validate_session_model("claude", &model, &info, None).is_ok(), supported);
    assert!(validate_acp_model_connection(&model, Some("unreviewed-agent")).is_err());
    assert!(validate_acp_model_connection(&model, None).is_err());
    info.key = Some("fixture-legacy-key".into());
    assert!(validate_session_model("unreviewed-agent", &model, &info, None).is_err());
    assert!(acp_connection_protocol(&model, "codex").is_err());

    use vw_api_acp_model::acp_model_source::AcpModelSourceRejectionReason as Reason;
    model.capabilities.catalog_execution.as_mut().unwrap().tool_calls_unsupported = true;
    assert_eq!(acp_connection_protocol(&model, "claude"), Err(Reason::UnsupportedModelCapability.message()));
    model.capabilities.catalog_execution.as_mut().unwrap().tool_calls_unsupported = false;
    model.api.protocols = Some(Vec::new());
    assert_eq!(acp_connection_protocol(&model, "claude"), Err(Reason::UnsupportedProtocol.message()));
    model.api.protocols = Some(vec![model_protocols::ProtocolEndpoint {
        protocol: Messages,
        url: format!("{}/messages", model.api.url),
        deployment: model.api.url.clone(),
        authentication: model_protocols::ProtocolAuthentication::None {},
        models: model_protocols::ProtocolModelScope::All {},
        evidence: vec![model_protocols::ProtocolEvidence {
            kind: model_protocols::ProtocolEvidenceKind::Configuration,
            source: "loopback fixture".into(),
            reference: "Messages operation".into(),
            checked_at: "2026-12-02".into(),
        }],
    }]);
    assert_eq!(acp_connection_protocol(&model, "claude"), Err(Reason::MissingCredentials.message()));
}

#[test]
fn managed_gemini_subscription_admission_requires_the_official_responses_route() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Gemini;

    let mut model = bound_model("openai", "openai-responses");
    model.id = "gpt-6.2-sol".into();
    model.api.id = model.id.clone();
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "gemini").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Gemini),
    );
    for url in ["https://example.invalid/v1", "https://chatgpt.com/backend-api/codex"] {
        model.api.url = url.into();
        assert!(acp_connection_protocol(&model, "gemini").is_err());
    }
}

#[test]
fn managed_codebuddy_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.temperature = false;
    assert_eq!(
        acp_connection_protocol(&model, "codebuddy").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "codebuddy").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "codebuddy").is_err());
}

#[test]
fn managed_droid_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "droid").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "droid").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "droid").is_err());
}

#[test]
fn managed_goose_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "goose").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "goose").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "goose").is_err());
}

#[test]
fn managed_hermes_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "hermes").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "hermes").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "hermes").is_err());
}

#[test]
fn managed_iflow_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.temperature = false;
    assert_eq!(
        acp_connection_protocol(&model, "iflow").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "iflow").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "iflow").is_err());
}

#[test]
fn managed_kilocode_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "kilocode").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "kilocode").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "kilocode").is_err());
}

#[test]
fn managed_qoder_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "qoder").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "qoder").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "qoder").is_err());
}

#[test]
fn managed_qwen_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "qwen").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "qwen").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "qwen").is_err());
}

#[test]
fn managed_trae_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "trae").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "trae").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "trae").is_err());
}

#[test]
fn managed_autohand_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "autohand").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "autohand").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "autohand").is_err());
}

#[test]
fn managed_deepagents_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "deepagents").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "deepagents").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "deepagents").is_err());
}

#[test]
fn managed_dimcode_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "dimcode").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "dimcode").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "dimcode").is_err());
}

#[test]
fn managed_dirac_subscription_requires_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    let mut model = bound_model("openai", "openai-responses");
    model.api.url = "https://api.openai.com/v1".into();
    assert_eq!(
        acp_connection_protocol(&model, "dirac").ok(),
        cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
    );
    model.api.url = "https://example.invalid/v1".into();
    assert!(acp_connection_protocol(&model, "dirac").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.catalog_execution = None;
    assert!(acp_connection_protocol(&model, "dirac").is_err());
}

#[test]
fn managed_chat_subscriptions_require_bound_official_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Chat;

    for agent in ["aionrs", "corust-agent", "cortex-code", "glm-acp-agent", "grok", "harn", "junie", "mimo-code", "omp", "poolside", "sigit", "stakpak", "vtcode"] {
        let mut model = bound_model("openai", "openai-responses");
        model.api.url = "https://api.openai.com/v1".into();
        assert_eq!(
            acp_connection_protocol(&model, agent).ok(),
            cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Chat),
        );
        model.api.url = "https://example.invalid/v1".into();
        assert!(acp_connection_protocol(&model, agent).is_err());
        model.api.url = "https://api.openai.com/v1".into();
        model.capabilities.catalog_execution = None;
        assert!(acp_connection_protocol(&model, agent).is_err());
    }
}

#[test]
fn managed_claude_bound_responses_requires_the_official_openai_endpoint() {
    use crate::prompt::{acp_connection_protocol, validate_acp_model_connection};
    use model_protocols::ModelProtocol::Messages;

    let mut model = bound_model("openai", "openai-responses");
    assert!(acp_connection_protocol(&model, "claude").is_err());
    model.api.url = "https://api.openai.com/v1".into();
    model.capabilities.temperature = false;
    assert_eq!(acp_connection_protocol(&model, "claude"), Ok(Messages));
    let supported = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    assert_eq!(validate_acp_model_connection(&model, Some("claude")).is_ok(), supported);
    assert_eq!(validate_session_model("claude", &model, &bound_provider(&model), None).is_ok(), supported);

    model.provider_id = "other-provider".into();
    assert!(acp_connection_protocol(&model, "claude").is_err());
}

#[test]
fn managed_messages_subscriptions_require_bound_official_bearer_responses() {
    use crate::prompt::acp_connection_protocol;
    use model_protocols::ModelProtocol::Messages;

    for agent in ["amp-acp", "nova"] {
        let mut model = bound_model("openai", "openai-responses");
        model.api.url = "https://api.openai.com/v1".into();
        assert_eq!(
            acp_connection_protocol(&model, agent).ok(),
            cfg!(all(target_os = "macos", target_arch = "aarch64")).then_some(Messages),
        );
        for url in ["https://example.invalid/v1", "https://chatgpt.com/backend-api/codex"] {
            model.api.url = url.into();
            assert!(acp_connection_protocol(&model, agent).is_err());
        }
        model.api.url = "https://api.openai.com/v1".into();
        model.capabilities.catalog_execution = None;
        assert!(acp_connection_protocol(&model, agent).is_err());
    }
}

#[test]
fn managed_acp_bound_connection_admission_rejects_changed_connection_and_deployment() {
    use crate::prompt::validate_acp_model_snapshot;

    fn connection(model: &mut provider::Model) -> &mut provider::ModelConnectionRef {
        model.capabilities.catalog_execution.as_mut().unwrap().connection.as_mut().unwrap()
    }

    let model = bound_model("bound-provider", "anthropic");
    let mut info = bound_provider(&model);
    let mut current = model.clone();
    assert_eq!(validate_acp_model_snapshot(&model, &current), Ok(()));
    let mut legacy = test_provider(Some("fixture-legacy-key"));
    legacy.id = model.provider_id.clone();
    assert!(validate_session_model("claude", &model, &legacy, None).is_err());

    connection(&mut current).revision = "rotated-revision".into();
    assert!(validate_acp_model_snapshot(&model, &current).is_err());
    info.models.insert(model.id.clone(), current.clone());
    assert!(validate_session_model("claude", &model, &info, None).is_err());

    current = model.clone();
    connection(&mut current).id = "switched-connection".into();
    assert!(validate_acp_model_snapshot(&model, &current).is_err());
    current = model.clone();
    current.api.url = "http://127.0.0.1:3210/another-deployment".into();
    assert!(validate_acp_model_snapshot(&model, &current).is_err());
    current = model.clone();
    current.capabilities.catalog_execution.as_mut().unwrap().connection = None;
    assert!(validate_acp_model_snapshot(&model, &current).is_err());
}

#[tokio::test]
async fn managed_acp_bound_connection_admission_preserves_cli_local() {
    let bound = bound_model("bound-provider", "anthropic");
    let selected = Some(format!("{}/{}", bound.provider_id, bound.id));
    let models = std::sync::Arc::new(std::sync::Mutex::new(HashMap::from([
        (selected.clone(), bound),
    ])));
    let route = crate::prompt::TURN_CONNECTION_MODELS.scope(
        models,
        crate::prompt::resolve_model_for_options(
            selected,
            &json!({"acp_agent": "claude", "acp_model_source": "cli_local"}),
        ),
    ).await.expect("CLI-local selection bypasses the gateway catalog and turn binding");
    assert_eq!(route.provider_id, "acp");
    assert_eq!(route.id, "claude");
    assert!(route.connection().is_none());
}

#[test]
fn managed_acp_bound_connection_admission_rejects_configured_credentials() {
    use crate::acp::model_source::validate_connection_environment;

    let mut config = agent_config::schema::AcpAgentConfig::default();
    assert!(validate_connection_environment("claude", &config).is_ok());
    config.env.insert("ANTHROPIC_API_KEY".into(), "fixture-key".into());
    assert!(validate_connection_environment("claude", &config).is_err());
    config.env.clear();
    config.env.insert(acp_client::CONNECTION_RELAY_ENV.into(), "1".into());
    assert!(validate_connection_environment("claude", &config).is_err());
}

#[test]
fn agent_model_inheritance_validates_credentials_and_model_snapshot() {
    let mut model = test_model("github-copilot");
    let info = test_provider(Some("fixture-provider-key"));
    assert!(super::validate_session_model("claude", &model, &info, None).is_ok());
    assert!(
        super::validate_session_model(
            "claude",
            &model,
            &test_provider(Some(auth::OAUTH_DUMMY_KEY)),
            None
        )
        .is_err()
    );
    let api = auth::Info::Api(auth::ApiInfo { key: "fixture-api-key".into() });
    assert!(
        super::validate_session_model("claude", &model, &test_provider(None), Some(&api)).is_ok()
    );
    model.api.adapter = "acp".into();
    assert!(super::validate_session_model("claude", &model, &info, None).is_err());
    model.api.adapter = "openai-compatible".into();
    model.status = "disabled".into();
    assert!(super::validate_session_model("claude", &model, &info, None).is_err());
    model.status = "active".into();
    model.provider_id = "different-provider".into();
    assert!(super::validate_session_model("claude", &model, &info, None).is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn employee_acp_host_sends_only_current_text_and_restores_original_id() {
    use crate::acp::{
        host::{EmployeeAcpKind, EmployeeAcpLaunch},
        host_migration_20_tests::{CacheHost, EMPLOYEE_EXECUTABLE, EMPLOYEE_LAUNCH, REQUEST_CONFIG},
    };
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

    const ROOT: &str = "SHIJU_EMPLOYEE_ACP_HOST_FIXTURE";
    let Some(root) = std::env::var_os(ROOT) else {
        let root = tempfile::tempdir().unwrap();
        let name = format!(
            "{}::employee_acp_host_sends_only_current_text_and_restores_original_id",
            module_path!().split_once("::").unwrap().1
        );
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--nocapture"])
            .env(ROOT, root.path())
            .env("VIBEWINDOW_TEST_ROOT", root.path())
            .env("VIBEWINDOW_CONFIG_DIR", root.path())
            .env("HOME", root.path())
            .env(EMPLOYEE_ACP_CREDENTIAL_ENV, "must-not-inherit")
            .status()
            .unwrap();
        assert!(status.success());
        assert!(root.path().join("requests").is_file());
        return;
    };
    let root = PathBuf::from(root).canonicalize().unwrap();
    let executable = root.join("shiju");
    fs::write(
        &executable,
        r#"#!/bin/sh
exec /usr/bin/env python3 -c '
import json, os, pathlib, sys
os.chdir(pathlib.Path(sys.argv.pop(1)).parent)
employee = sys.argv[1:2] == ["employee-acp"]
if employee:
    assert sys.argv[2:] == ["--employee-id", "worker-1", "--employee-kind", "private", "--state-dir", os.getcwd(), "--account-scope", "fixture-account"]
    assert os.environ.get("SHIJU_EMPLOYEE_ACP_CREDENTIAL") == "fixture-turn-credential"
else:
    assert "SHIJU_EMPLOYEE_ACP_CREDENTIAL" not in os.environ
pending = None
for line in sys.stdin:
    request = json.loads(line)
    method = request.get("method")
    if method != "session/cancel" and ("id" not in request or method is None):
        continue
    with open("requests", "a") as capture:
        capture.write(line)
    if method == "session/cancel":
        assert request["params"]["sessionId"] == "employee-fixture"
        print(json.dumps({"jsonrpc": "2.0", "id": pending, "result": {"stopReason": "cancelled"}}), flush=True)
        pending = None
        continue
    if method == "session/prompt" and request["params"]["prompt"][0]["text"] == "wait for stop":
        pending = request["id"]
        continue
    response = {"jsonrpc": "2.0", "id": request["id"]}
    if method == "initialize":
        result = {"protocolVersion": 1, "agentCapabilities": {"loadSession": True}, "authMethods": []}
    elif method == "session/new":
        result = {"sessionId": "employee-fixture" if employee else "generic-fixture"}
    elif method == "session/load" and pathlib.Path("reject-load").exists():
        response["error"] = {"code": -32602, "message": "fixture could not restore"}
        print(json.dumps(response), flush=True)
        continue
    elif method in ("session/load", "session/prompt"):
        text = "history replay" if method == "session/load" else "reply"
        print(json.dumps({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": request["params"]["sessionId"], "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}}}), flush=True)
        result = {"stopReason": "end_turn"} if method == "session/prompt" else {}
    else:
        result = {}
    response["result"] = result
    print(json.dumps(response), flush=True)
' "$0" "$@"
"#,
    ).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let launch = EmployeeAcpLaunch {
        employee_id: "worker-1".into(),
        kind: EmployeeAcpKind::Private,
        account_scope: "fixture-account".into(),
        state_dir: root.clone(),
        credential: "fixture-turn-credential".into(),
        stop: None,
    };
    let mut config = agent_config::schema::Config::default();
    for backend in ["employee-acp", "local-fixture"] {
        config.acp.insert(
            backend.into(),
            agent_config::schema::AcpAgentConfig {
                command: if backend == "employee-acp" {
                    "must-not-execute".into()
                } else {
                    executable.display().to_string()
                },
                args: vec![],
                env: [(EMPLOYEE_ACP_CREDENTIAL_ENV.to_owned(), "must-not-inherit".into())].into(),
            },
        );
    }
    let model = test_model("unused-provider");
    let provider = test_provider(None);
    let messages = json!([
        {"role":"system","content":"local system context"},
        {"role":"user","content":"old text"},
        {"role":"assistant","content":"old answer"},
        {"role":"user","content":"<system-reminder>workspace rules</system-reminder>"},
        {"role":"user","content":"  current text\n"},
        {"role":"user","content":"local hook", "_vw_source":{"kind":"context"}}
    ]);
    let replies = std::sync::Mutex::new(Vec::new());
    let request = async |backend: &str,
                         session: &str,
                         messages: &Value,
                         source: &str,
                         abort: Option<&tokio::sync::watch::Receiver<bool>>| {
        let mut options = json!({
            "cwd": root, "acp_agent": backend, "acp_model_source": source,
            "acp_close_client_after_request": true,
        });
        if backend == "employee-acp" {
            options["full_access"] = json!(true);
            options["acp_force_new_session"] = json!(true);
            options["acp_history_strategy"] = json!("full");
            options["acp_allowed_tools"] = json!(["shell"]);
            options["acp_session_model"] = json!("unused");
        }
        do_stream_request_acp::<CacheHost>(
            &model,
            &provider,
            None,
            &options,
            messages,
            session,
            abort,
            &mut |event| {
                if let StreamEvent::Delta(text) = event {
                    replies.lock().unwrap().push(text);
                }
            },
        )
        .await
    };
    EMPLOYEE_EXECUTABLE.scope(executable, REQUEST_CONFIG.scope(config, async {
        let error = request("employee-acp", "employee-chat", &messages, "session_model", None)
            .await.unwrap_err();
        assert!(error.to_string().contains("authorized session binding"));
        EMPLOYEE_LAUNCH.scope(launch.clone(), async {
            let invalid = json!([{"role":"user","content":[{"type":"image_url","image_url":{"url":"file:///private"}}]}]);
            assert!(request("employee-acp", "employee-chat", &invalid, "session_model", None).await.is_err());
            assert!(!root.join("requests").exists());
            request("employee-acp", "employee-chat", &messages, "session_model", None).await.unwrap();
            acp_storage::close_session("employee-fixture").await.unwrap();
            request("employee-acp", "employee-chat", &messages, "session_model", None).await.unwrap();
            fs::write(root.join("reject-load"), "").unwrap();
            assert!(request("employee-acp", "employee-chat", &messages, "session_model", None).await.is_err());
        }).await;
        let capture = fs::read_to_string(root.join("requests")).unwrap();
        let frames: Vec<Value> = capture.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        let methods = |method: &'static str| frames.iter().filter(move |frame| frame["method"] == method);
        assert_eq!(methods("session/new").count(), 1);
        assert_eq!(methods("session/load").count(), 2);
        assert!(methods("session/load").all(|frame| frame["params"]["sessionId"] == "employee-fixture"));
        assert_eq!(methods("session/prompt").count(), 2);
        assert!(methods("session/prompt").all(|frame| frame["params"]["prompt"] == json!([
            {"type":"text","text":"  current text\n"}
        ])));
        assert_eq!(methods("session/new").next().unwrap()["params"]["mcpServers"], json!([]));
        let capabilities = &methods("initialize").next().unwrap()["params"]["clientCapabilities"];
        assert_ne!(capabilities["terminal"], true);
        assert_ne!(capabilities["fs"]["readTextFile"], true);
        assert_ne!(capabilities["fs"]["writeTextFile"], true);
        assert!(!capture.contains("fixture-turn-credential"));
        assert_eq!(*replies.lock().unwrap(), ["reply", "reply"]);
        let record = acp_storage::resolve_session_record("employee-fixture").await.unwrap();
        assert!(record.agent_config.is_none());
        assert!(!serde_json::to_string(&record).unwrap().contains("fixture-turn-credential"));

        fs::remove_file(root.join("reject-load")).unwrap();
        let (cancel, abort) = tokio::sync::watch::channel(false);
        let pending = json!([{"role":"user","content":"wait for stop"}]);
        EMPLOYEE_LAUNCH.scope(launch, async {
            let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(15), async {
                tokio::join!(
                    request("employee-acp", "employee-chat", &pending, "session_model", Some(&abort)),
                    async {
                        while !fs::read_to_string(root.join("requests")).unwrap().contains("wait for stop") {
                            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                        }
                        cancel.send(true).unwrap();
                    },
                )
            }).await.unwrap();
            assert!(matches!(result, Err(Error::Aborted)));
        }).await;
        assert!(fs::read_to_string(root.join("requests")).unwrap().contains("session/cancel"));

        let mut generic_messages = messages.clone();
        generic_messages.as_array_mut().unwrap().pop();
        request("local-fixture", "generic-chat", &generic_messages, "cli_local", None).await.unwrap();
        let capture = fs::read_to_string(root.join("requests")).unwrap();
        let frame: Value = capture.lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .rfind(|frame| frame["method"] == "session/prompt").unwrap();
        let prompt = frame["params"]["prompt"][0]["text"].as_str().unwrap();
        assert!(prompt.contains("workspace rules"));
        assert!(prompt.contains("current text"));
    })).await;
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn auggie_bound_environment_allows_only_the_pinned_update_guard() {
    use crate::acp::model_source::validate_connection_environment;

    let mut config = agent_config::schema::AcpAgentConfig::default();
    config.env.insert("AUGMENT_DISABLE_AUTO_UPDATE".into(), "1".into());
    assert!(validate_connection_environment("auggie", &config).is_ok());
    config.env.insert("AUGMENT_SESSION_AUTH".into(), "fixture".into());
    assert!(validate_connection_environment("auggie", &config).is_err());
    config.env.remove("AUGMENT_SESSION_AUTH");
    config.env.insert("AUGMENT_DISABLE_AUTO_UPDATE".into(), "0".into());
    assert!(validate_connection_environment("auggie", &config).is_err());
}

#[test]
fn acp_native_10_rejects_source_backend_and_legacy_conflicts() {
    use crate::acp::config::native_patch;
    let mut fields = json!({"acp_native_selection":{"backend":"fixture","values":[{"address":"model","value":"A"}]}});
    assert!(native_patch(&fields,"fixture",false).is_err());
    assert!(native_patch(&fields,"other",true).is_err());
    fields["acp_session_config"] = json!({"effort":"high"});
    assert!(native_patch(&fields,"fixture",true).is_err());
    assert_eq!(native_patch(&json!({}),"fixture",true).unwrap(),None);
    assert_eq!(native_patch(&json!({"acp_native_selection":null}),"fixture",true).unwrap(),Some(None));
}

#[cfg(unix)]
#[tokio::test]
async fn acp_native_10_first_prompt_switch_reconnect_clear_and_fork() {
    use crate::acp::host_migration_20_tests::{CacheHost, REQUEST_CONFIG};
    use std::{fs,path::PathBuf};
    const ROOT: &str = "SHIJU_NATIVE_10_FIXTURE";
    let Some(root) = std::env::var_os(ROOT) else {
        let root = tempfile::tempdir().unwrap();
        let name = format!("{}::acp_native_10_first_prompt_switch_reconnect_clear_and_fork",
            module_path!().split_once("::").unwrap().1);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact",&name,"--nocapture"])
            .env(ROOT,root.path()).env("HOME",root.path())
            .env("VIBEWINDOW_CONFIG_DIR",root.path()).env("VIBEWINDOW_TEST_ROOT",root.path())
            .status().unwrap();
        assert!(status.success());
        assert!(root.path().join("prompts").is_file());
        return;
    };
    let root = PathBuf::from(root).canonicalize().unwrap();
    let script = root.join("fixture.py");
    fs::write(&script,include_str!("native_peer_test.py")).unwrap();
    let mut cfg = agent_config::schema::Config::default();
    cfg.acp.insert("local-fixture".into(),agent_config::schema::AcpAgentConfig {
        command:"python3".into(),args:vec![script.display().to_string()],env:Default::default()
    });
    let send = async |session: &str, patch: Option<Value>| {
        let mut options = json!({"acp_agent":"local-fixture","cwd":root,"acp_model_source":"cli_local",
            "acp_close_client_after_request":true});
        if let Some(value) = patch { options["acp_native_selection"] = value; }
        do_stream_request_acp::<CacheHost>(&test_model("acp"),&test_provider(None),None,&options,
            &json!([{"role":"user","content":"hello"}]),session,None,&mut |_|{}).await
    };
    let select = |model:&str,effort:&str| Some(json!({"backend":"local-fixture","values":[
        {"address":{"config":"effort"},"value":effort},
        {"address":{"config":"engine /模型"},"value":model},
        {"address":{"config":"fast"},"value":true}
    ]}));
    REQUEST_CONFIG.scope(cfg, async {
        send("original",select("A","high")).await.unwrap();
        assert!(send("original",select("B","high")).await.is_err());
        send("original",select("B","max")).await.unwrap();
        fs::write(root.join("fork"),"").unwrap();
        send("fork",None).await.unwrap();
        send("original",None).await.unwrap();
        send("original",Some(Value::Null)).await.unwrap();
        let rows: Vec<Value> = fs::read_to_string(root.join("prompts")).unwrap().lines()
            .map(|line|serde_json::from_str(line).unwrap()).collect();
        assert_eq!(rows,[
            json!(["s","A","high",true]),json!(["s","B","max",true]),
            json!(["fork","A","low",false]),json!(["s","B","max",true]),json!(["s","A","low",false])
        ]);
    }).await;
}
