use super::*;

#[test]
fn runtime_baseline_keeps_inactive_models_only_for_connection_projection() {
    let mut provider = from_models_dev_provider(
        serde_json::from_value(serde_json::json!({
            "id": "local", "name": "Local",
            "models": {
                "on": {"id": "on", "name": "On"},
                "off": {"id": "off", "name": "Off"}
            }
        }))
        .unwrap(),
    );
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

#[test]
fn from_models_dev_provider_disabled_matches_by_value_conversion_with_disabled_status() {
    let raw: provider_model_cache::Provider = serde_json::from_value(serde_json::json!({
        "id": "demo",
        "name": "Demo Provider",
        "api": "https://demo.example/v1",
        "env": ["DEMO_API_KEY"],
        "models": {
            "m1": {"id": "m1", "name": "Model 1", "reasoning": true}
        }
    }))
    .unwrap();

    let converted_ref = from_models_dev_provider_disabled(&raw);
    let mut converted_val = from_models_dev_provider(raw);
    for model in converted_val.models.values_mut() {
        model.status = "disabled".to_string();
    }

    assert_eq!(converted_ref.id, converted_val.id);
    assert_eq!(converted_ref.name, converted_val.name);
    assert_eq!(converted_ref.env, converted_val.env);
    assert_eq!(converted_ref.models.len(), converted_val.models.len());
    assert_eq!(converted_ref.models["m1"].status, "disabled");
    assert_eq!(converted_ref.models["m1"].api.url, converted_val.models["m1"].api.url);
    assert_eq!(
        converted_ref.models["m1"].capabilities.reasoning,
        converted_val.models["m1"].capabilities.reasoning
    );
}
