//! 外部模型目录转换为运行时提供商状态的测试。
//!
//! 覆盖适配器兼容别名、上下文窗口继承、可选元数据默认值与映射过滤。

use super::*;
use serde_json::json;
use std::collections::HashMap;

fn raw_provider() -> RawProvider {
    RawProvider {
        protocols: None,
        npm: None,
        api: Some("https://api.example.test/v1".to_string()),
        name: "Example".to_string(),
        env: vec!["EXAMPLE_API_KEY".to_string()],
        id: "example".to_string(),
        adapter: Some("provider-adapter".to_string()),
        models: HashMap::new(),
    }
}

fn raw_model(id: &str) -> RawModel {
    RawModel {
        protocols: None,
        id: id.to_string(),
        canonical_model_id: None,
        name: "Example Model".to_string(),
        family: Some("example-family".to_string()),
        release_date: "2026-01-02".to_string(),
        attachment: true,
        reasoning: Some(true),
        reasoning_options: None,
        temperature: true,
        tool_call: Some(true),
        interleaved: None,
        cost: None,
        limit: models::ModelLimit { context: 128_000, input: Some(64_000), output: 8_192 },
        modalities: None,
        experimental: None,
        status: None,
        options: HashMap::new(),
        headers: None,
        provider: None,
        variants: None,
    }
}

#[test]
fn state_default_has_no_providers() {
    let state = State::default();

    assert!(state.providers.is_empty());
}

#[test]
fn normalize_adapter_uses_default_for_blank_input() {
    assert_eq!(normalize_adapter(""), default_adapter());
    assert_eq!(normalize_adapter("   "), default_adapter());
}

#[test]
fn normalize_adapter_maps_historical_aliases() {
    assert_eq!(normalize_adapter("acp"), default_adapter());
    assert_eq!(normalize_adapter("Agent-Client-Protocol"), default_adapter());
    assert_eq!(normalize_adapter("agent_client_protocol"), default_adapter());
}

#[test]
fn normalize_adapter_preserves_trimmed_custom_adapter() {
    assert_eq!(normalize_adapter("  CustomAdapter  "), "CustomAdapter");
}

#[test]
fn model_limit_resolution_uses_defaults_only_for_missing_or_zero_values() {
    let fallback = resolve_model_limit(None, None, None);

    assert_eq!(fallback.context, DEFAULT_MODEL_CONTEXT_LIMIT);
    assert_eq!(fallback.input, Some(DEFAULT_MODEL_INPUT_LIMIT));
    assert_eq!(fallback.output, DEFAULT_MODEL_OUTPUT_LIMIT);

    let explicit = resolve_model_limit(Some(12_345), Some(10_000), Some(2_048));
    assert_eq!(explicit.context, 12_345);
    assert_eq!(explicit.input, Some(10_000));
    assert_eq!(explicit.output, 2_048);

    let output_not_applicable = resolve_model_limit(Some(0), Some(0), Some(0));
    assert_eq!(output_not_applicable.context, DEFAULT_MODEL_CONTEXT_LIMIT);
    assert_eq!(output_not_applicable.input, Some(DEFAULT_MODEL_INPUT_LIMIT));
    assert_eq!(output_not_applicable.output, 0);
}

#[test]
fn catalog_input_fallback_respects_the_published_context_and_output() {
    let provider = raw_provider();
    let mut raw = raw_model("published-context");
    for (context, output, expected_input) in [
        (128_000, 16_384, 111_616),
        (32_768, 8_192, 24_576),
        (1_000_000, 32_768, DEFAULT_MODEL_INPUT_LIMIT),
        (65_536, 65_536, 65_536),
        (1_000, 2_000, 1_000),
    ] {
        raw.limit = models::ModelLimit { context, input: None, output };
        let model = from_models_dev_model(&provider, &raw);
        assert_eq!(model.limit.input, Some(expected_input));
        assert_eq!(effective_input_window(&model.limit), expected_input);
    }
}

#[test]
fn legacy_large_context_input_limit_uses_new_default() {
    let resolved = resolve_model_limit(Some(200_000), Some(28_672), Some(4_096));

    assert_eq!(resolved.input, Some(200_000));
}

#[test]
fn legacy_small_context_input_limit_stays_bounded() {
    let resolved = resolve_model_limit(Some(32_768), Some(28_672), Some(4_096));

    assert_eq!(resolved.input, Some(28_672));
}

#[test]
fn explicit_context_expansion_updates_inherited_input_window() {
    let base = ModelLimit { context: 128_000, input: Some(28_672), output: 4_096 };

    let resolved = resolve_model_limit_with_base(Some(333_333_333), None, None, Some(&base));

    assert_eq!(resolved.context, 333_333_333);
    assert_eq!(resolved.input, Some(200_000));
    assert_eq!(resolved.output, 4_096);
}

#[test]
fn explicit_input_limit_still_wins_over_expanded_context() {
    let base = ModelLimit { context: 128_000, input: Some(28_672), output: 4_096 };

    let resolved =
        resolve_model_limit_with_base(Some(333_333_333), Some(200_000), None, Some(&base));

    assert_eq!(resolved.context, 333_333_333);
    assert_eq!(resolved.input, Some(200_000));
}

#[test]
fn expanded_context_replaces_a_persisted_inherited_input_limit() {
    let base = ModelLimit { context: 128_000, input: Some(28_672), output: 4_096 };

    let resolved =
        resolve_model_limit_with_base(Some(333_333_333), Some(28_672), None, Some(&base));

    assert_eq!(resolved.input, Some(200_000));
}

#[test]
fn effective_input_window_matches_runtime_default_limit() {
    let limit = resolve_model_limit(None, None, None);

    assert_eq!(super::effective_input_window(&limit), DEFAULT_MODEL_INPUT_LIMIT);
}

#[test]
fn from_models_dev_model_uses_model_adapter_before_provider_adapter() {
    let provider = raw_provider();
    let mut model = raw_model("model-a");
    model.provider = Some(models::ModelProviderInfo {
        protocols: None,
        adapter: "model-adapter".to_string(),
        npm: None,
        api: None,
        shape: None,
    });

    let converted = from_models_dev_model(&provider, &model);

    assert_eq!(converted.api.adapter, "model-adapter");
}

#[test]
fn from_models_dev_model_uses_provider_adapter_when_model_adapter_missing() {
    let provider = raw_provider();
    let model = raw_model("model-a");

    let converted = from_models_dev_model(&provider, &model);

    assert_eq!(converted.api.adapter, "provider-adapter");
}

#[test]
fn from_models_dev_model_uses_default_adapter_when_no_adapter_configured() {
    let mut provider = raw_provider();
    provider.adapter = None;
    let model = raw_model("model-a");

    let converted = from_models_dev_model(&provider, &model);

    assert_eq!(converted.api.adapter, default_adapter());
}

#[test]
fn from_models_dev_model_converts_full_model_metadata() {
    let provider = raw_provider();
    let mut model = raw_model("model-full");
    model.interleaved = Some(models::ModelInterleaved::Field { field: "messages".to_string() });
    model.cost = Some(models::ModelCost {
        input: Some(1.25),
        output: Some(2.5),
        cache_read: Some(0.25),
        cache_write: Some(0.5),
        context_over_200k: Some(models::ModelCostOver200k {
            input: 3.0,
            output: 4.0,
            cache_read: Some(0.75),
            cache_write: Some(1.0),
        }),
    });
    model.modalities = Some(models::ModelModalities {
        input: vec!["text".to_string(), "audio".to_string(), "image".to_string()],
        output: vec!["text".to_string(), "video".to_string(), "pdf".to_string()],
    });
    model.status = Some("deprecated".to_string());
    model.headers = Some(HashMap::from([("x-test".to_string(), "yes".to_string())]));
    model.options = HashMap::from([("temperature".to_string(), json!(0.2))]);
    model.variants = Some(HashMap::from([(
        "fast".to_string(),
        HashMap::from([("model".to_string(), json!("model-fast"))]),
    )]));

    let converted = from_models_dev_model(&provider, &model);

    assert_eq!(converted.id, "model-full");
    assert_eq!(converted.provider_id, "example");
    assert_eq!(converted.api.id, "model-full");
    assert_eq!(converted.api.url, "https://api.example.test/v1");
    assert_eq!(converted.name, "Example Model");
    assert_eq!(converted.family.as_deref(), Some("example-family"));
    assert!(converted.capabilities.temperature);
    assert!(converted.capabilities.reasoning);
    assert!(converted.capabilities.attachment);
    assert!(converted.capabilities.toolcall);
    assert!(converted.capabilities.input.text);
    assert!(converted.capabilities.input.audio);
    assert!(converted.capabilities.input.image);
    assert!(!converted.capabilities.input.video);
    assert!(!converted.capabilities.input.pdf);
    assert!(converted.capabilities.output.text);
    assert!(!converted.capabilities.output.audio);
    assert!(!converted.capabilities.output.image);
    assert!(converted.capabilities.output.video);
    assert!(converted.capabilities.output.pdf);
    match converted.capabilities.interleaved {
        InterleavedCapability::Field { field } => assert_eq!(field, "messages"),
        InterleavedCapability::Bool(_) => panic!("expected field interleaved capability"),
    }
    assert_eq!(converted.cost.input, 1.25);
    assert_eq!(converted.cost.output, 2.5);
    assert_eq!(converted.cost.cache.read, 0.25);
    assert_eq!(converted.cost.cache.write, 0.5);
    let over_200k = converted.cost.experimental_over_200k.expect("over 200k cost");
    assert_eq!(over_200k.input, 3.0);
    assert_eq!(over_200k.output, 4.0);
    assert_eq!(over_200k.cache.read, 0.75);
    assert_eq!(over_200k.cache.write, 1.0);
    assert_eq!(converted.limit.context, 128_000);
    assert_eq!(converted.limit.input, Some(64_000));
    assert_eq!(converted.limit.output, 8_192);
    assert_eq!(converted.status, "deprecated");
    assert_eq!(converted.headers.get("x-test").map(String::as_str), Some("yes"));
    assert_eq!(converted.options.get("temperature"), Some(&json!(0.2)));
    assert_eq!(
        converted.variants.get("fast").and_then(|v| v.get("model")),
        Some(&json!("model-fast"))
    );
    assert_eq!(converted.release_date, "2026-01-02");
}

#[test]
fn from_models_dev_model_defaults_missing_optional_metadata() {
    let mut provider = raw_provider();
    provider.api = None;
    let model = raw_model("model-defaults");

    let converted = from_models_dev_model(&provider, &model);

    assert_eq!(converted.api.url, "");
    assert_eq!(converted.cost.input, 0.0);
    assert_eq!(converted.cost.output, 0.0);
    assert_eq!(converted.cost.cache.read, 0.0);
    assert_eq!(converted.cost.cache.write, 0.0);
    assert!(converted.cost.experimental_over_200k.is_none());
    assert!(!converted.capabilities.input.text);
    assert!(!converted.capabilities.input.audio);
    assert!(!converted.capabilities.input.image);
    assert!(!converted.capabilities.input.video);
    assert!(!converted.capabilities.input.pdf);
    assert!(!converted.capabilities.output.text);
    assert!(!converted.capabilities.output.audio);
    assert!(!converted.capabilities.output.image);
    assert!(!converted.capabilities.output.video);
    assert!(!converted.capabilities.output.pdf);
    match converted.capabilities.interleaved {
        InterleavedCapability::Bool(value) => assert!(!value),
        InterleavedCapability::Field { .. } => panic!("expected bool interleaved capability"),
    }
    assert_eq!(converted.status, "active");
    assert!(converted.headers.is_empty());
    assert!(converted.variants.is_empty());
}

#[test]
fn from_models_dev_model_preserves_bool_interleaved_value() {
    let provider = raw_provider();
    let mut model = raw_model("model-interleaved");
    model.interleaved = Some(models::ModelInterleaved::Bool(true));

    let converted = from_models_dev_model(&provider, &model);

    match converted.capabilities.interleaved {
        InterleavedCapability::Bool(value) => assert!(value),
        InterleavedCapability::Field { .. } => panic!("expected bool interleaved capability"),
    }
}

#[test]
fn from_models_dev_model_defaults_missing_cache_costs() {
    let provider = raw_provider();
    let mut model = raw_model("model-cost-defaults");
    model.cost = Some(models::ModelCost {
        input: Some(1.0),
        output: Some(2.0),
        cache_read: None,
        cache_write: None,
        context_over_200k: Some(models::ModelCostOver200k {
            input: 3.0,
            output: 4.0,
            cache_read: None,
            cache_write: None,
        }),
    });

    let converted = from_models_dev_model(&provider, &model);

    assert_eq!(converted.cost.cache.read, 0.0);
    assert_eq!(converted.cost.cache.write, 0.0);
    let over_200k = converted.cost.experimental_over_200k.expect("over 200k cost");
    assert_eq!(over_200k.cache.read, 0.0);
    assert_eq!(over_200k.cache.write, 0.0);
}

#[test]
fn from_models_dev_provider_converts_provider_and_models() {
    let mut provider = raw_provider();
    provider.models = HashMap::from([
        ("first".to_string(), raw_model("model-one")),
        ("second".to_string(), raw_model("model-two")),
    ]);

    let converted = from_models_dev_provider(provider);

    assert_eq!(converted.id, "example");
    assert_eq!(converted.name, "Example");
    assert!(matches!(converted.source, ProviderSource::Custom));
    assert_eq!(converted.env, vec!["EXAMPLE_API_KEY"]);
    assert!(converted.key.is_none());
    assert!(converted.options.is_empty());
    assert_eq!(converted.models.len(), 2);
    assert!(converted.models.contains_key("model-one"));
    assert!(converted.models.contains_key("model-two"));
}

#[test]
fn as_string_map_extracts_only_string_values_from_object() {
    let value = json!({
        "text": "kept",
        "number": 1,
        "bool": true,
        "null": null
    });

    let mapped = as_string_map(&value);

    assert_eq!(mapped, HashMap::from([("text".to_string(), "kept".to_string())]));
}

#[test]
fn as_string_map_returns_empty_map_for_non_object() {
    assert!(as_string_map(&json!(["not", "an", "object"])).is_empty());
}

#[test]
fn builtin_model_limit_returns_none_for_any_input() {
    assert_eq!(builtin_model_limit("provider", "model"), None);
}

#[test]
fn custom_model_reasoning_preserves_explicit_and_provider_capabilities() {
    assert!(resolve_model_capabilities(&json!({}), None, true).reasoning);
    assert!(!resolve_model_capabilities(&json!({}), None, false).reasoning);
    assert!(!resolve_model_capabilities(&json!({"reasoning": false}), None, true).reasoning);
    assert!(resolve_model_capabilities(&json!({"reasoning": true}), None, false).reasoning);
    let base = default_model_capabilities();
    assert!(!resolve_model_capabilities(&json!({}), Some(&base), true).reasoning);
    assert!(resolve_model_capabilities(&json!({"reasoning": true}), Some(&base), false).reasoning);
}

#[test]
fn reasoning_options_survive_catalog_conversion_and_explicit_overrides() {
    let mut raw = raw_model("alias");
    raw.reasoning_options =
        serde_json::from_value(json!([{"type": "effort", "values": ["high", "max"]}])).unwrap();
    let model = from_models_dev_model(&raw_provider(), &raw);
    assert_eq!(model.capabilities.reasoning_options, raw.reasoning_options);
    let inherited = resolve_model_capabilities(&json!({}), Some(&model.capabilities), true);
    assert_eq!(inherited.reasoning_options, raw.reasoning_options);
    let disabled = resolve_model_capabilities(
        &json!({"reasoning_options": []}),
        Some(&model.capabilities),
        true,
    );
    assert_eq!(disabled.reasoning_options, Some(vec![]));
}

#[test]
fn non_chat_models_do_not_inherit_chat_token_defaults() {
    for (input, output) in [("text", "audio"), ("audio", "text"), ("text", ""), ("image", "text")] {
        let mut raw = raw_model("non-chat");
        raw.limit = models::ModelLimit { context: 0, input: None, output: 0 };
        raw.modalities = Some(models::ModelModalities {
            input: vec![input.into()],
            output: if output.is_empty() { vec![] } else { vec![output.into()] },
        });
        let model = from_models_dev_model(&raw_provider(), &raw);
        assert_eq!(model.limit.context, 0);
        assert_eq!(model.limit.input, None);
        assert_eq!(model.limit.output, 0);
    }
}

#[test]
fn unknown_chat_model_still_receives_conservative_defaults() {
    let mut raw = raw_model("unknown-chat");
    raw.limit = models::ModelLimit { context: 0, input: None, output: 0 };
    raw.modalities =
        Some(models::ModelModalities { input: vec!["text".into()], output: vec!["text".into()] });
    let model = from_models_dev_model(&raw_provider(), &raw);
    assert_eq!(model.limit.context, DEFAULT_MODEL_CONTEXT_LIMIT);
    assert_eq!(model.limit.output, DEFAULT_MODEL_OUTPUT_LIMIT);
}

#[test]
fn model_protocol_008_sdk_and_model_override_priority() {
    for (provider_adapter, model_provider, expected) in [
        (None, json!({}), "anthropic"),
        (None, json!({"api": "https://model.test/v1"}), "anthropic"),
        (None, json!({"npm": "@ai-sdk/openai-compatible"}), "openai-compatible"),
        (Some("explicit-parent"), json!({"npm": "@ai-sdk/openai-compatible"}), "explicit-parent"),
        (
            Some("explicit-parent"),
            json!({"adapter": "explicit-model", "npm": "@ai-sdk/openai-compatible"}),
            "explicit-model",
        ),
        (None, json!({"npm": "@ai-sdk/amazon-bedrock/mantle"}), "@ai-sdk/amazon-bedrock/mantle"),
    ] {
        let provider: RawProvider = serde_json::from_value(json!({
            "npm": "@ai-sdk/anthropic", "adapter": provider_adapter,
            "api": "https://parent.test/v1"
        }))
        .unwrap();
        let model: RawModel =
            serde_json::from_value(json!({"id": "fixture", "provider": model_provider})).unwrap();
        assert_eq!(from_models_dev_model(&provider, &model).api.adapter, expected);
    }
}

#[test]
fn model_protocol_008_preserves_raw_declarations() {
    let source = json!({
        "npm": "@ai-sdk/anthropic",
        "models": {"fixture": {"provider": {
            "npm": "@ai-sdk/amazon-bedrock/mantle",
            "api": "https://bedrock-mantle.${AWS_REGION}.api.aws/v1", "shape": "responses"
        }}}
    });
    let provider: RawProvider = serde_json::from_value(source.clone()).unwrap();
    let roundtrip = serde_json::to_value(provider).unwrap();
    assert_eq!(roundtrip["npm"], source["npm"]);
    assert_eq!(
        roundtrip["models"]["fixture"]["provider"]["npm"],
        source["models"]["fixture"]["provider"]["npm"]
    );
    assert_eq!(
        roundtrip["models"]["fixture"]["provider"]["api"],
        source["models"]["fixture"]["provider"]["api"]
    );
    assert_eq!(roundtrip["models"]["fixture"]["provider"]["shape"], "responses");
}

#[test]
fn model_protocol_008_known_sdks_and_blank_declarations() {
    for (npm, expected) in [
        ("@ai-sdk/openai", "openai-responses"),
        ("@ai-sdk/google", "google"),
        ("unknown-sdk", "unknown-sdk"),
    ] {
        let provider: RawProvider = serde_json::from_value(json!({"npm": npm})).unwrap();
        let model: RawModel =
            serde_json::from_value(json!({"provider": {"adapter": "  ", "npm": " "}})).unwrap();
        assert_eq!(from_models_dev_model(&provider, &model).api.adapter, expected);
    }
}

#[test]
fn model_protocol_010_projection_preserves_explicit_empty_protocols() {
    let raw: RawProvider = serde_json::from_value(serde_json::json!({
        "id":"fixture", "api":"https://provider.example", "protocols":[],
        "models":{"m":{"id":"m", "provider":{"api":"https://model.example"}, "protocols":[]}}
    }))
    .unwrap();
    let model = from_models_dev_model(&raw, &raw.models["m"]);
    assert_eq!(model.api.url, "https://model.example");
    assert_eq!(model.api.protocols, Some(vec![]));
}

#[test]
fn model_protocol_010_invalid_explicit_facts_disable_inference() {
    let mut api = super::ApiInfo {
        id: "m".into(),
        url: "https://private.example".into(),
        adapter: "openai-compatible".into(),
        protocols: None,
    };
    apply_api_overrides(&mut api, &json!({"protocols":[{"protocol":"unknown"}]}), None);
    assert_eq!(api.protocols, Some(vec![]));
}

#[test]
fn model_protocol_010_explicit_model_facts_override_provider_and_catalog() {
    let endpoint = json!({
        "protocol":"messages", "url":"https://private.example/v1/messages", "deployment":"private",
        "authentication":{"kind":"bearer"}, "models":{"kind":"models","ids":["m"]},
        "evidence":[{"kind":"configuration","source":"user","reference":"provider.models.m", "checked_at":"2026-11-11"}]
    });
    let mut api: ApiInfo = serde_json::from_value(json!({"id":"m","url":"https://catalog.example", "adapter":"anthropic", "protocols":[endpoint.clone()]})).unwrap();
    apply_api_overrides(
        &mut api,
        &json!({"api":"https://provider.example", "protocols":[]}),
        Some(
            &json!({"provider":{"api":"https://private.example", "protocols":[endpoint.clone()]}}),
        ),
    );
    assert_eq!(api.url, "https://private.example");
    assert_eq!(serde_json::to_value(&api.protocols).unwrap(), json!([endpoint]));
    apply_api_overrides(&mut api, &json!({"api":"https://another.example"}), None);
    assert_eq!(api.protocols, None);
}

#[test]
fn model_protocol_010_model_provider_can_explicitly_disable_protocols() {
    let raw: RawProvider = serde_json::from_value(json!({
        "id":"fixture", "api":"https://provider.example",
        "models":{"m":{"id":"m", "provider":{"protocols":[]}}}
    }))
    .unwrap();
    assert_eq!(from_models_dev_model(&raw, &raw.models["m"]).api.protocols, Some(vec![]));
}

#[test]
fn model_protocol_010_provider_empty_protocols_survive_model_endpoint_override() {
    let raw: RawProvider = serde_json::from_value(json!({
        "id":"fixture", "api":"https://provider.example", "protocols":[],
        "models":{"m":{"id":"m", "provider":{"api":"https://model.example"}}}
    }))
    .unwrap();
    assert_eq!(from_models_dev_model(&raw, &raw.models["m"]).api.protocols, Some(vec![]));
}

#[test]
fn model_protocol_010_null_model_overrides_preserve_provider_configuration() {
    let mut api: ApiInfo = serde_json::from_value(
        json!({"id":"m","url":"https://catalog.example", "adapter":"openai-compatible"}),
    )
    .unwrap();
    apply_api_overrides(
        &mut api,
        &json!({"api":"https://configured.example", "adapter":"anthropic", "protocols":[]}),
        Some(&json!({"protocols":null, "provider":{"api":null, "adapter":null}})),
    );
    assert_eq!(api.url, "https://configured.example");
    assert_eq!(api.adapter, "anthropic");
    assert_eq!(api.protocols, Some(vec![]));
}
