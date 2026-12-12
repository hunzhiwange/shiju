use super::*;
use agent_config::runtime::Config;
#[cfg(not(target_arch = "wasm32"))]
use agent_config::runtime_schema::EmailConfig;
use agent_config::runtime_schema::{
    DingTalkConfig, QQConfig, QQReceiveMode,
    WebhookConfig,
};

#[test]
fn registry_has_entries() {
    let entries = all_integrations();
    assert!(entries.len() >= 50, "Expected 50+ integrations, got {}", entries.len());
}

#[test]
fn all_categories_represented() {
    let entries = all_integrations();
    for cat in IntegrationCategory::all() {
        let count = entries.iter().filter(|e| e.category == *cat).count();
        assert!(count > 0, "Category {cat:?} has no entries");
    }
}

#[test]
fn status_functions_dont_panic() {
    let config = Config::default();
    let entries = all_integrations();
    for entry in &entries {
        let _ = (entry.status_fn)(&config);
    }
}

#[test]
fn no_duplicate_names() {
    let entries = all_integrations();
    let mut seen = std::collections::HashSet::new();
    for entry in &entries {
        assert!(seen.insert(entry.name), "Duplicate integration name: {}", entry.name);
    }
}

#[test]
fn no_empty_names_or_descriptions() {
    let entries = all_integrations();
    for entry in &entries {
        assert!(!entry.name.is_empty(), "Found integration with empty name");
        assert!(
            !entry.description.is_empty(),
            "Integration '{}' has empty description",
            entry.name
        );
    }
}

#[test]
fn coming_soon_integrations_stay_coming_soon() {
    let config = Config::default();
    let entries = all_integrations();
    for name in ["Spotify", "Home Assistant"] {
        let entry = entries.iter().find(|e| e.name == name).unwrap();
        assert!(
            matches!((entry.status_fn)(&config), IntegrationStatus::ComingSoon),
            "{name} should be ComingSoon"
        );
    }
}

#[test]
fn lm_studio_available_when_not_selected_as_default_provider() {
    let config = Config::default();
    let entries = all_integrations();
    let lm_studio = entries.iter().find(|e| e.name == "LM Studio").unwrap();
    assert!(matches!((lm_studio.status_fn)(&config), IntegrationStatus::Available));
}

#[test]
fn lm_studio_active_for_lmstudio_default_provider_aliases() {
    let entries = all_integrations();
    let lm_studio = entries.iter().find(|e| e.name == "LM Studio").unwrap();

    let mut config = Config { default_provider: Some("lmstudio".to_string()), ..Config::default() };
    assert!(matches!((lm_studio.status_fn)(&config), IntegrationStatus::Active));

    config.default_provider = Some("lm-studio".to_string());
    assert!(matches!((lm_studio.status_fn)(&config), IntegrationStatus::Active));
}

#[test]
fn email_available_when_not_configured() {
    let config = Config::default();
    let entries = all_integrations();
    let email = entries.iter().find(|e| e.name == "Email").unwrap();
    assert!(matches!((email.status_fn)(&config), IntegrationStatus::Available));
}

#[test]
fn shell_and_filesystem_always_active() {
    let config = Config::default();
    let entries = all_integrations();
    for name in ["Shell", "File System"] {
        let entry = entries.iter().find(|e| e.name == name).unwrap();
        assert!(
            matches!((entry.status_fn)(&config), IntegrationStatus::Active),
            "{name} should always be Active"
        );
    }
}

#[test]
fn macos_active_on_macos() {
    let config = Config::default();
    let entries = all_integrations();
    let macos = entries.iter().find(|e| e.name == "macOS").unwrap();
    let status = (macos.status_fn)(&config);
    if cfg!(target_os = "macos") {
        assert!(matches!(status, IntegrationStatus::Active));
    } else {
        assert!(matches!(status, IntegrationStatus::Available));
    }
}

#[test]
fn category_counts_reasonable() {
    let entries = all_integrations();
    let chat_count = entries.iter().filter(|e| e.category == IntegrationCategory::Chat).count();
    let ai_count = entries.iter().filter(|e| e.category == IntegrationCategory::AiModel).count();
    assert!(chat_count >= 5, "Expected 5+ chat integrations, got {chat_count}");
    assert!(ai_count >= 5, "Expected 5+ AI model integrations, got {ai_count}");
}

#[test]
fn regional_provider_aliases_activate_expected_ai_integrations() {
    let entries = all_integrations();

    let mut config =
        Config { default_provider: Some("minimax-cn".to_string()), ..Config::default() };

    let minimax = entries.iter().find(|e| e.name == "MiniMax").unwrap();
    assert!(matches!((minimax.status_fn)(&config), IntegrationStatus::Active));

    config.default_provider = Some("glm-cn".to_string());
    let glm = entries.iter().find(|e| e.name == "GLM").unwrap();
    assert!(matches!((glm.status_fn)(&config), IntegrationStatus::Active));

    config.default_provider = Some("moonshot-intl".to_string());
    let moonshot = entries.iter().find(|e| e.name == "Moonshot").unwrap();
    assert!(matches!((moonshot.status_fn)(&config), IntegrationStatus::Active));

    config.default_provider = Some("qwen-intl".to_string());
    let qwen = entries.iter().find(|e| e.name == "Qwen").unwrap();
    assert!(matches!((qwen.status_fn)(&config), IntegrationStatus::Active));

    config.default_provider = Some("zai-cn".to_string());
    let zai = entries.iter().find(|e| e.name == "Z.AI").unwrap();
    assert!(matches!((zai.status_fn)(&config), IntegrationStatus::Active));

    config.default_provider = Some("baidu".to_string());
    let qianfan = entries.iter().find(|e| e.name == "Qianfan").unwrap();
    assert!(matches!((qianfan.status_fn)(&config), IntegrationStatus::Active));
}

fn entry<'a>(entries: &'a [IntegrationEntry], name: &str) -> &'a IntegrationEntry {
    entries.iter().find(|entry| entry.name == name).unwrap_or_else(|| panic!("{name} missing"))
}

#[test]
fn default_provider_matcher_is_case_insensitive_and_handles_missing_values() {
    let empty = Config::default();
    assert!(!default_provider_matches(&empty, &["zai"]));

    let config = Config { default_provider: Some("ZAI-CN".to_string()), ..Config::default() };
    assert!(default_provider_matches(&config, &["zai", "zai-cn"]));
    assert!(!default_provider_matches(&config, &["glm", "glm-cn"]));
}

#[test]
fn configured_chat_channels_become_active() {
    let entries = all_integrations();
    let mut config = Config::default();

    config.channels_config.webhook = Some(WebhookConfig { port: 8787, secret: None });
    config.channels_config.dingtalk = Some(DingTalkConfig {
        client_id: "ding-id".into(),
        client_secret: "ding-secret".into(),
        allowed_users: vec![],
    });
    config.channels_config.qq = Some(QQConfig {
        app_id: "qq-id".into(),
        app_secret: "qq-secret".into(),
        allowed_users: vec![],
        receive_mode: QQReceiveMode::Webhook,
    });

    for name in ["Webhooks", "DingTalk", "QQ Official"] {
        assert_eq!((entry(&entries, name).status_fn)(&config), IntegrationStatus::Active, "{name}");
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn email_becomes_active_when_configured() {
    let entries = all_integrations();
    let mut config = Config::default();
    config.channels_config.email =
        Some(EmailConfig { imap_host: "imap.example.test".into(), ..EmailConfig::default() });

    assert_eq!((entry(&entries, "Email").status_fn)(&config), IntegrationStatus::Active);
}

#[test]
fn ai_provider_entries_reflect_provider_and_model_configuration() {
    let entries = all_integrations();
    let mut config = Config {
        default_provider: Some("openrouter".into()),
        api_key: Some("sk-test".into()),
        ..Config::default()
    };
    assert_eq!((entry(&entries, "OpenRouter").status_fn)(&config), IntegrationStatus::Active);

    for (provider, name) in [
        ("anthropic", "Anthropic"),
        ("openai", "OpenAI"),
        ("ollama", "Ollama"),
        ("perplexity", "Perplexity"),
        ("venice", "Venice"),
        ("vercel", "Vercel AI"),
        ("cloudflare", "Cloudflare AI"),
        ("synthetic", "Synthetic"),
        ("opencode", "OpenCode Zen"),
        ("dashscope", "Qwen"),
        ("qianfan", "Qianfan"),
    ] {
        config = Config { default_provider: Some(provider.to_string()), ..Config::default() };
        assert_eq!((entry(&entries, name).status_fn)(&config), IntegrationStatus::Active, "{name}");
    }

    for (model, name) in [
        ("google/gemini-pro", "Google"),
        ("deepseek/deepseek-chat", "DeepSeek"),
        ("x-ai/grok", "xAI"),
        ("mistral-large", "Mistral"),
    ] {
        config = Config { default_model: Some(model.to_string()), ..Config::default() };
        assert_eq!((entry(&entries, name).status_fn)(&config), IntegrationStatus::Active, "{name}");
    }
}

#[test]
fn openrouter_requires_api_key_even_when_selected() {
    let entries = all_integrations();
    let mut config =
        Config { default_provider: Some("openrouter".to_string()), ..Config::default() };

    assert_eq!((entry(&entries, "OpenRouter").status_fn)(&config), IntegrationStatus::Available);

    config.api_key = Some("sk-test".to_string());
    assert_eq!((entry(&entries, "OpenRouter").status_fn)(&config), IntegrationStatus::Active);
}

#[test]
fn available_and_always_active_ai_entries_are_stable() {
    let entries = all_integrations();
    let config = Config::default();

    for name in ["Together AI", "Fireworks AI", "Cohere"] {
        assert_eq!(
            (entry(&entries, name).status_fn)(&config),
            IntegrationStatus::Available,
            "{name}"
        );
    }
    assert_eq!((entry(&entries, "Groq").status_fn)(&config), IntegrationStatus::Active);
}

#[test]
fn platform_entries_reflect_current_target() {
    let entries = all_integrations();
    let config = Config::default();

    let linux_status = (entry(&entries, "Linux").status_fn)(&config);
    if cfg!(target_os = "linux") {
        assert_eq!(linux_status, IntegrationStatus::Active);
    } else {
        assert_eq!(linux_status, IntegrationStatus::Available);
    }

    assert_eq!((entry(&entries, "Windows").status_fn)(&config), IntegrationStatus::Available);
    assert_eq!((entry(&entries, "iOS").status_fn)(&config), IntegrationStatus::Available);
    assert_eq!((entry(&entries, "Android").status_fn)(&config), IntegrationStatus::Available);
}
