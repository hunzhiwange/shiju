use super::*;

#[test]
fn runtime_baseline_keeps_inactive_models_only_for_connection_projection() {
    let mut provider = from_models_dev_provider(serde_json::from_value(serde_json::json!({
        "id": "local", "name": "Local",
        "models": {
            "on": {"id": "on", "name": "On"},
            "off": {"id": "off", "name": "Off"}
        }
    })).unwrap());
    provider.models.get_mut("on").unwrap().status = "active".into();
    provider.models.get_mut("off").unwrap().status = "disabled".into();
    let settings = State { providers: HashMap::from([("local".into(), provider)]) };
    let mut connections = model_catalog::ConnectionCatalogs::new();
    let runtime = runtime_baseline(&settings, &connections);
    assert_eq!(runtime.providers["local"].models.len(), 1);
    assert!(runtime.providers["local"].models.contains_key("on"));
    connections.insert("local".into(), model_catalog::ConnectionCatalog::Unavailable);
    let bound = runtime_baseline(&settings, &connections);
    assert_eq!(bound.providers["local"].models.len(), 2);
    assert_eq!(settings.providers["local"].models.len(), 2);
}

#[test]
fn config_fingerprint_tracks_provider_snapshot() {
    let base = config::Config::default();
    let mut changed = base.clone();
    changed.providers.insert("custom".to_string(), serde_json::json!({"models": {}}));

    assert_eq!(config_fingerprint(&base), config_fingerprint(&base));
    assert_ne!(config_fingerprint(&base), config_fingerprint(&changed));
}

#[test]
fn suggestions_prefer_close_candidates() {
    let suggestions = suggest("opnai", vec!["openai", "anthropic"]);
    assert!(suggestions.contains(&"openai".to_string()));
}

#[test]
fn config_fingerprint_ignores_unrelated_configuration() {
    let base = config::Config::default();
    let mut changed = base.clone();
    changed.default_model = Some("openai/gpt-test".to_string());

    assert_eq!(config_fingerprint(&base), config_fingerprint(&changed));
}

#[test]
fn suggestions_drop_distant_candidates() {
    let suggestions = suggest("openai", vec!["anthropic", "gemini", "local"]);

    assert!(suggestions.is_empty());
}

#[test]
fn suggestions_rank_exact_match_first_and_limit_results() {
    let suggestions =
        suggest("openai", vec!["openai-compatible", "openair", "openapi", "openai", "opena"]);

    assert_eq!(suggestions.len(), 3);
    assert_eq!(suggestions.first().map(String::as_str), Some("openai"));
}

#[test]
fn suggestions_handle_empty_inputs() {
    assert!(suggest("", vec![]).is_empty());
    assert!(suggest("provider", vec![]).is_empty());
}

#[test]
fn shiju_model_credential_changes_invalidate_provider_fingerprint() {
    let config = config::Config::default();
    let first = auth::Info::Api(auth::ApiInfo { key: "first-model-key".to_string() });
    let next = auth::Info::Api(auth::ApiInfo { key: "next-model-key".to_string() });
    let fingerprint = |info| config_fingerprint_with_shiju_auth(&config, info);
    assert_ne!(fingerprint(None), fingerprint(Some(&first)));
    assert_ne!(fingerprint(Some(&first)), fingerprint(Some(&next)));
    assert_eq!(fingerprint(Some(&first)), fingerprint(Some(&first)));
}
