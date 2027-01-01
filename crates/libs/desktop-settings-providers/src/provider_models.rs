use crate::provider_state::{CustomProviderDraft, CustomProviderProtocol, ModelCapabilityDefaults};
use auth_file_store as shared_auth;
use desktop_i18n::settings_models::messages::Feedback;
use model_types as model_provider;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

pub fn auth_filepath() -> std::path::PathBuf {
    let base = directories::BaseDirs::new();
    let home = base
        .as_ref()
        .map(|b| std::path::PathBuf::from(b.home_dir()))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let data = base
        .as_ref()
        .map(|b| std::path::PathBuf::from(b.data_dir()).join(config_runtime_paths::APP_DIR_NAME))
        .unwrap_or_else(|| {
            home.join(".local").join("share").join(config_runtime_paths::APP_DIR_NAME)
        });
    shared_auth::resolve_filepath(&home, &data)
}

#[cfg(test)]
#[path = "provider_models_tests.rs"]
mod models_tests;

pub fn merge_discovered_model_drafts(
    existing: &mut Vec<crate::provider_state::CustomProviderModelDraft>,
    discovered: Vec<String>,
) {
    let mut merged = BTreeMap::new();

    for model in existing.drain(..) {
        let model_id = model.model_id.trim().to_string();
        if model_id.is_empty() {
            continue;
        }
        merged
            .entry(model_id.clone())
            .or_insert(crate::provider_state::CustomProviderModelDraft { model_id, ..model });
    }

    for model_id in discovered {
        let model_id = model_id.trim().to_string();
        if model_id.is_empty() {
            continue;
        }
        merged.entry(model_id.clone()).or_insert(crate::provider_state::CustomProviderModelDraft {
            model_id,
            display_name: String::new(),
            ..Default::default()
        });
    }

    *existing = merged.into_values().collect();
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn discover_custom_provider_models(
    draft: CustomProviderDraft,
) -> Result<Vec<String>, Feedback> {
    use provider_model_discovery::{discover_openai_compatible_models, is_real_bearer};

    let bearer = is_real_bearer(&draft.api_key).then_some(draft.api_key.as_str());
    let api_base = draft.base_url.trim().trim_end_matches('/');
    if api_base.is_empty() {
        return Err(Feedback::owned("基础 URL 不能为空", vec![]));
    }

    let models = discover_openai_compatible_models(api_base, bearer)
        .await
        .map_err(|error| discovery_error_message(error.category()))?;
    if models.is_empty() {
        return Err(Feedback::owned("未发现可用模型", vec![]));
    }
    Ok(models)
}

#[cfg(not(target_arch = "wasm32"))]
fn discovery_error_message(category: &str) -> Feedback {
    Feedback::discovery(category)
}

#[cfg(target_arch = "wasm32")]
pub async fn discover_custom_provider_models(
    _draft: CustomProviderDraft,
) -> Result<Vec<String>, Feedback> {
    Err(Feedback::owned("当前平台暂不支持自动发现模型", vec![]))
}

pub(crate) fn merge_custom_provider_draft(
    provider_id: &str,
    raw: &Value,
    settings: &model_provider::Info,
    catalog_model_ids: &HashSet<String>,
) -> Result<CustomProviderDraft, Feedback> {
    let mut draft = custom_provider_draft_from_value(provider_id, raw)?;
    let mut by_id = BTreeMap::new();
    for model in draft.models.drain(..) {
        let model_id = model.model_id.trim().to_string();
        if model_id.is_empty() {
            continue;
        }
        by_id.insert(model_id, model);
    }

    let mut settings_models = settings.models.values().cloned().collect::<Vec<_>>();
    settings_models = model_provider::sort(settings_models);

    let raw_models = raw.get("models").and_then(Value::as_object);
    let mut models = Vec::with_capacity(settings_models.len() + by_id.len());
    for settings_model in settings_models {
        let from_catalog = catalog_model_ids.contains(&settings_model.id);
        let raw_has_limit = raw_models
            .and_then(|models| models.get(&settings_model.id))
            .and_then(Value::as_object)
            .and_then(|model| model.get("limit"))
            .and_then(Value::as_object)
            .is_some_and(|limit| !limit.is_empty());
        let mut model = by_id
            .remove(&settings_model.id)
            .unwrap_or_else(|| model_draft_from_settings_model(&settings_model, from_catalog));
        overlay_settings_model_onto_draft(&mut model, &settings_model, from_catalog);
        if !raw_has_limit {
            model.default_limits = Some(model_limit_defaults(&settings_model.limit));
        }
        models.push(model);
    }
    for (_, mut leftover) in by_id {
        leftover.from_catalog = catalog_model_ids.contains(&leftover.model_id);
        models.push(leftover);
    }
    models.sort_by(|left, right| left.model_id.cmp(&right.model_id));
    draft.models = models;

    if draft.display_name.trim().is_empty() {
        draft.display_name = settings.name.clone();
    }
    if draft.base_url.trim().is_empty()
        && let Some(api) = settings.models.values().find_map(|model| {
            let url = model.api.url.trim();
            (!url.is_empty()).then(|| url.to_string())
        })
    {
        draft.base_url = api;
    }
    Ok(draft)
}

pub(crate) fn draft_from_settings_provider(
    provider_id: &str,
    settings: &model_provider::Info,
    catalog_model_ids: &HashSet<String>,
) -> CustomProviderDraft {
    let mut settings_models = settings.models.values().cloned().collect::<Vec<_>>();
    settings_models = model_provider::sort(settings_models);
    let models = settings_models
        .iter()
        .map(|model| {
            let from_catalog = catalog_model_ids.contains(&model.id);
            let mut draft = model_draft_from_settings_model(model, from_catalog);
            overlay_settings_model_onto_draft(&mut draft, model, from_catalog);
            draft
        })
        .collect::<Vec<_>>();
    let base_url = settings
        .models
        .values()
        .find_map(|model| {
            let url = model.api.url.trim();
            (!url.is_empty()).then(|| url.to_string())
        })
        .unwrap_or_default();
    CustomProviderDraft {
        provider_id: provider_id.to_string(),
        display_name: settings.name.clone(),
        api_protocols: settings
            .models
            .values()
            .find(|model| model.api.url == base_url)
            .map(|model| vec![inferred_protocol(&model.api.url, &model.api.adapter)])
            .unwrap_or_else(|| vec![CustomProviderProtocol::Chat]),
        api_protocols_edited: false,
        base_url,
        api_key: String::new(),
        headers: vec![crate::provider_state::ProviderHeaderDraft::default()],
        models: if models.is_empty() {
            vec![crate::provider_state::CustomProviderModelDraft::default()]
        } else {
            models
        },
    }
}

fn model_limit_defaults(limit: &model_provider::ModelLimit) -> crate::state::ModelLimitDefaults {
    crate::state::ModelLimitDefaults {
        context_limit: if limit.context > 0 { limit.context.to_string() } else { String::new() },
        input_limit: limit
            .input
            .filter(|value| *value > 0)
            .map(|value| value.to_string())
            .unwrap_or_default(),
        output_limit: if limit.output > 0 { limit.output.to_string() } else { String::new() },
    }
}

pub(crate) fn catalog_model_limit_defaults(
    model: &provider_model_cache::Model,
) -> crate::state::ModelLimitDefaults {
    const DEFAULT_CONTEXT: u64 = 200_000;
    const DEFAULT_INPUT: u64 = 200_000;
    const DEFAULT_OUTPUT: u64 = 4_096;
    const LEGACY_INPUT: u64 = 28_672;

    let non_chat_modality = model.modalities.as_ref().is_some_and(|modalities| {
        !(modalities.input.iter().any(|item| item == "text")
            && modalities.output.iter().any(|item| item == "text"))
    });
    let (context, input, output) = if non_chat_modality {
        (model.limit.context, model.limit.input, model.limit.output)
    } else {
        let known_context = (model.limit.context > 0).then_some(model.limit.context);
        let context = known_context.unwrap_or(DEFAULT_CONTEXT);
        let output = if model.limit.output > 0 { model.limit.output } else { DEFAULT_OUTPUT };
        let input = model
            .limit
            .input
            .filter(|value| *value > 0)
            .map(|value| {
                if value == LEGACY_INPUT && context >= DEFAULT_CONTEXT {
                    DEFAULT_INPUT
                } else {
                    value
                }
            })
            .unwrap_or_else(|| {
                known_context.map_or(DEFAULT_INPUT, |ctx| {
                    let available = ctx.saturating_sub(output);
                    DEFAULT_INPUT.min(if available > 0 { available } else { ctx })
                })
            });
        (context, Some(input), output)
    };
    crate::state::ModelLimitDefaults {
        context_limit: if context > 0 { context.to_string() } else { String::new() },
        input_limit: input
            .filter(|value| *value > 0)
            .map(|value| value.to_string())
            .unwrap_or_default(),
        output_limit: if output > 0 { output.to_string() } else { String::new() },
    }
}

fn model_draft_from_settings_model(
    model: &model_provider::Model,
    from_catalog: bool,
) -> crate::provider_state::CustomProviderModelDraft {
    let defaults = model_limit_defaults(&model.limit);
    crate::provider_state::CustomProviderModelDraft {
        model_id: model.id.clone(),
        display_name: model.name.clone(),
        family: model.family.clone().unwrap_or_default(),
        context_limit: defaults.context_limit.clone(),
        input_limit: defaults.input_limit.clone(),
        output_limit: defaults.output_limit.clone(),
        default_limits: Some(defaults),
        inherited_capabilities: Some(model_capability_defaults(model)),
        enabled: model.status == "active",
        from_catalog,
        original_model_id: Some(model.id.clone()),
        ..Default::default()
    }
}

fn overlay_settings_model_onto_draft(
    draft: &mut crate::provider_state::CustomProviderModelDraft,
    settings_model: &model_provider::Model,
    from_catalog: bool,
) {
    draft.inherited_capabilities = Some(model_capability_defaults(settings_model));
    draft.enabled = settings_model.status == "active";
    draft.from_catalog = from_catalog;
    draft.original_model_id = Some(settings_model.id.clone());
    if draft.display_name.trim().is_empty() {
        draft.display_name = settings_model.name.clone();
    }
    if draft.family.trim().is_empty() {
        draft.family = settings_model.family.clone().unwrap_or_default();
    }
    let context_was_explicit = !draft.context_limit.trim().is_empty();
    if draft.context_limit.trim().is_empty() && settings_model.limit.context > 0 {
        draft.context_limit = settings_model.limit.context.to_string();
    }
    let inherited_input_was_persisted = context_was_explicit
        && draft
            .context_limit
            .parse::<u64>()
            .ok()
            .is_some_and(|context| context > settings_model.limit.context)
        && draft.input_limit.parse::<u64>().ok() == settings_model.limit.input;
    if inherited_input_was_persisted {
        draft.input_limit.clear();
    }
    if draft.input_limit.trim().is_empty()
        && !context_was_explicit
        && let Some(input) = settings_model.limit.input.filter(|value| *value > 0)
    {
        draft.input_limit = input.to_string();
    }
    if draft.output_limit.trim().is_empty() && settings_model.limit.output > 0 {
        draft.output_limit = settings_model.limit.output.to_string();
    }
}

fn model_capability_defaults(model: &model_provider::Model) -> ModelCapabilityDefaults {
    let input_modalities = capability_io_modalities(&model.capabilities.input);
    let output_modalities = capability_io_modalities(&model.capabilities.output);
    ModelCapabilityDefaults {
        reasoning: model.capabilities.reasoning,
        reasoning_efforts: extract_reasoning_efforts_from_options(
            model.capabilities.reasoning_options.as_deref(),
        ),
        tool_call: model.capabilities.toolcall,
        temperature: model.capabilities.temperature,
        attachment: model.capabilities.attachment,
        interleaved: matches!(
            &model.capabilities.interleaved,
            model_provider::InterleavedCapability::Bool(true)
                | model_provider::InterleavedCapability::Field { .. }
        ),
        input_modalities,
        output_modalities,
    }
}

fn extract_reasoning_efforts_from_options(
    options: Option<&[model_provider::ReasoningOption]>,
) -> Vec<String> {
    let mut out = Vec::new();
    for option in options.unwrap_or_default() {
        if let model_provider::ReasoningOption::Effort { values } = option {
            for value in values {
                if !out.iter().any(|existing| existing == value) {
                    out.push(value.clone());
                }
            }
        }
    }
    out
}

fn capability_io_modalities(io: &model_provider::CapabilityIO) -> Vec<String> {
    [
        (io.text, "text"),
        (io.image, "image"),
        (io.audio, "audio"),
        (io.video, "video"),
        (io.pdf, "pdf"),
    ]
    .into_iter()
    .filter_map(|(enabled, modality)| enabled.then_some(modality.to_string()))
    .collect()
}

pub(crate) fn custom_provider_draft_from_value(
    provider_id: &str,
    raw: &Value,
) -> Result<CustomProviderDraft, Feedback> {
    let Some(obj) = raw.as_object() else {
        return Err(Feedback::owned("提供商 %s 的配置格式无效", vec![provider_id.to_string()]));
    };

    let headers = extract_shared_headers(obj);
    let models = obj
        .get("models")
        .and_then(Value::as_object)
        .map(|models| {
            let mut items = models
                .iter()
                .map(|(model_id, value)| custom_model_draft_from_value(model_id, value))
                .collect::<Vec<_>>();
            items.sort_by(|a, b| a.model_id.cmp(&b.model_id));
            items
        })
        .filter(|items| !items.is_empty())
        .unwrap_or_else(|| vec![crate::provider_state::CustomProviderModelDraft::default()]);

    let base_url = obj.get("api").and_then(Value::as_str).unwrap_or_default();
    let adapter = obj.get("adapter").and_then(Value::as_str).unwrap_or_default();
    let api_protocols = obj
        .get("api_protocols")
        .and_then(|value| value.get("enabled"))
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .or_else(|| {
            obj.get("protocols").and_then(Value::as_array).map(|endpoints| {
                endpoints
                    .iter()
                    .filter_map(|endpoint| {
                        serde_json::from_value(endpoint.get("protocol")?.clone()).ok()
                    })
                    .collect()
            })
        })
        .unwrap_or_else(|| vec![inferred_protocol(base_url, adapter)]);
    Ok(CustomProviderDraft {
        provider_id: provider_id.to_string(),
        display_name: obj.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
        base_url: base_url.to_string(),
        api_protocols,
        api_protocols_edited: false,
        api_key: String::new(),
        headers,
        models,
    })
}

fn inferred_protocol(base_url: &str, adapter: &str) -> CustomProviderProtocol {
    match adapter.trim() {
        "anthropic" => CustomProviderProtocol::Messages,
        "openai-responses" => CustomProviderProtocol::Responses,
        "google" => CustomProviderProtocol::Gemini,
        _ if base_url.trim().trim_end_matches('/').ends_with("/responses") => {
            CustomProviderProtocol::Responses
        }
        _ => CustomProviderProtocol::Chat,
    }
}

fn custom_model_draft_from_value(
    model_id: &str,
    value: &Value,
) -> crate::provider_state::CustomProviderModelDraft {
    let Some(model) = value.as_object() else {
        return crate::provider_state::CustomProviderModelDraft {
            model_id: model_id.to_string(),
            original_model_id: Some(model_id.to_string()),
            ..Default::default()
        };
    };

    let limit = model.get("limit").and_then(Value::as_object);
    let modalities = model.get("modalities").and_then(Value::as_object);
    let enabled = model
        .get("status")
        .and_then(Value::as_str)
        .map(|status| status == "active")
        .unwrap_or(true);
    crate::provider_state::CustomProviderModelDraft {
        model_id: model_id.to_string(),
        display_name: model.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
        family: model.get("family").and_then(Value::as_str).unwrap_or_default().to_string(),
        context_limit: limit
            .and_then(|limit| limit.get("context"))
            .and_then(Value::as_u64)
            .map(|value| value.to_string())
            .unwrap_or_default(),
        input_limit: limit
            .and_then(|limit| limit.get("input"))
            .and_then(Value::as_u64)
            .map(|value| value.to_string())
            .unwrap_or_default(),
        output_limit: limit
            .and_then(|limit| limit.get("output"))
            .and_then(Value::as_u64)
            .map(|value| value.to_string())
            .unwrap_or_default(),
        default_limits: None,
        reasoning: model.get("reasoning").and_then(Value::as_bool),
        reasoning_efforts: extract_reasoning_efforts_from_value(model.get("reasoning_options")),
        tool_call: model.get("tool_call").and_then(Value::as_bool),
        temperature: model.get("temperature").and_then(Value::as_bool),
        attachment: model.get("attachment").and_then(Value::as_bool),
        interleaved: model.get("interleaved").and_then(Value::as_bool),
        input_modalities: extract_modalities(modalities, "input"),
        output_modalities: extract_modalities(modalities, "output"),
        inherited_capabilities: None,
        enabled,
        from_catalog: false,
        limits_edited: false,
        original_model_id: Some(model_id.to_string()),
    }
}

fn extract_reasoning_efforts_from_value(value: Option<&Value>) -> Option<Vec<String>> {
    let items = value?.as_array()?;
    let parsed: Vec<model_provider::ReasoningOption> =
        items.iter().filter_map(|item| serde_json::from_value(item.clone()).ok()).collect();
    Some(extract_reasoning_efforts_from_options(Some(&parsed)))
}

fn extract_modalities(modalities: Option<&Map<String, Value>>, side: &str) -> Option<Vec<String>> {
    modalities
        .and_then(|modalities| modalities.get(side))
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect())
}

fn extract_shared_headers(
    obj: &Map<String, Value>,
) -> Vec<crate::provider_state::ProviderHeaderDraft> {
    let Some(models) = obj.get("models").and_then(Value::as_object) else {
        return vec![crate::provider_state::ProviderHeaderDraft::default()];
    };

    for model in models.values() {
        let Some(headers) =
            model.as_object().and_then(|model| model.get("headers")).and_then(Value::as_object)
        else {
            continue;
        };

        let mut items = headers
            .iter()
            .filter_map(|(key, value)| {
                value.as_str().map(|value| crate::provider_state::ProviderHeaderDraft {
                    key: key.clone(),
                    value: value.to_string(),
                })
            })
            .collect::<Vec<_>>();
        items.sort_by(|a, b| a.key.cmp(&b.key));
        if !items.is_empty() {
            return items;
        }
    }

    vec![crate::provider_state::ProviderHeaderDraft::default()]
}

pub(crate) fn custom_provider_patch_from_draft(
    draft: &CustomProviderDraft,
    existing_provider: Option<&Value>,
) -> Result<(String, Value), String> {
    let provider_id = draft.provider_id.trim().to_string();
    let base_url = draft.base_url.trim().to_string();
    validate_model_drafts(&draft.models).map_err(|e| e.to_string())?;
    let mut shared_headers = serde_json::Map::new();
    for h in &draft.headers {
        let k = h.key.trim();
        let v = h.value.trim();
        if k.is_empty() || v.is_empty() {
            continue;
        }
        shared_headers.insert(k.to_string(), serde_json::Value::String(v.to_string()));
    }

    let existing_models = existing_provider
        .and_then(Value::as_object)
        .and_then(|provider| provider.get("models"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let mut models_obj = serde_json::Map::new();
    let mut draft_model_ids = HashSet::new();
    let mut kept_model_ids = HashSet::new();
    for m in &draft.models {
        let model_id = m.model_id.trim();
        if model_id.is_empty() {
            continue;
        }
        draft_model_ids.insert(model_id.to_string());
        let existing_model = existing_models
            .get(model_id)
            .or_else(|| m.original_model_id.as_deref().and_then(|id| existing_models.get(id)));
        let existed_in_config = existing_model.is_some();
        if m.from_catalog && !m.enabled && !existed_in_config && !m.limits_edited {
            continue;
        }
        kept_model_ids.insert(model_id.to_string());
        let mut model_cfg = existing_model.and_then(Value::as_object).cloned().unwrap_or_default();
        if !m.display_name.trim().is_empty() {
            model_cfg.insert(
                "name".to_string(),
                serde_json::Value::String(m.display_name.trim().to_string()),
            );
        } else {
            model_cfg.remove("name");
        }
        if !m.family.trim().is_empty() {
            model_cfg.insert(
                "family".to_string(),
                serde_json::Value::String(m.family.trim().to_string()),
            );
        } else {
            model_cfg.remove("family");
        }
        for (key, value) in [
            ("reasoning", m.reasoning),
            ("tool_call", m.tool_call),
            ("temperature", m.temperature),
            ("attachment", m.attachment),
            ("interleaved", m.interleaved),
        ] {
            if let Some(value) = value {
                model_cfg.insert(key.to_string(), serde_json::Value::Bool(value));
            }
        }
        if let Some(efforts) = &m.reasoning_efforts {
            if efforts.is_empty() {
                model_cfg.insert("reasoning_options".to_string(), Value::Array(Vec::new()));
            } else {
                let mut options = model_cfg
                    .get("reasoning_options")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter(|item| {
                                item.get("type").and_then(Value::as_str) != Some("effort")
                            })
                            .cloned()
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                options.push(serde_json::json!({
                    "type": "effort",
                    "values": efforts,
                }));
                model_cfg.insert("reasoning_options".to_string(), Value::Array(options));
            }
        }
        let mut modalities =
            model_cfg.get("modalities").and_then(Value::as_object).cloned().unwrap_or_default();
        if let Some(input) = &m.input_modalities {
            modalities.insert(
                "input".to_string(),
                Value::Array(input.iter().map(|item| Value::String(item.clone())).collect()),
            );
        }
        if let Some(output) = &m.output_modalities {
            modalities.insert(
                "output".to_string(),
                Value::Array(output.iter().map(|item| Value::String(item.clone())).collect()),
            );
        }
        if modalities.is_empty() {
            model_cfg.remove("modalities");
        } else {
            model_cfg.insert("modalities".to_string(), Value::Object(modalities));
        }
        let existing_limit = existing_model
            .and_then(Value::as_object)
            .and_then(|model| model.get("limit"))
            .and_then(Value::as_object);
        let matches_default_limits = m.default_limits.as_ref().is_some_and(|defaults| {
            m.context_limit.trim() == defaults.context_limit
                && m.input_limit.trim() == defaults.input_limit
                && m.output_limit.trim() == defaults.output_limit
        });
        if matches_default_limits && !m.limits_edited {
            if existing_limit.is_some() {
                model_cfg.insert("limit".to_string(), Value::Null);
            } else {
                model_cfg.remove("limit");
            }
        } else {
            let mut limit = serde_json::Map::new();
            update_limit_field(&mut limit, existing_limit, "context", &m.context_limit, false)?;
            update_limit_field(&mut limit, existing_limit, "input", &m.input_limit, false)?;
            update_limit_field(&mut limit, existing_limit, "output", &m.output_limit, true)?;
            let has_non_null_limit = limit.values().any(|value| !value.is_null());
            if !has_non_null_limit {
                if existing_limit.is_some() {
                    model_cfg.insert("limit".to_string(), Value::Null);
                } else {
                    model_cfg.remove("limit");
                }
            } else {
                model_cfg.insert("limit".to_string(), Value::Object(limit));
            }
        }
        if !shared_headers.is_empty() {
            model_cfg
                .insert("headers".to_string(), serde_json::Value::Object(shared_headers.clone()));
        } else {
            model_cfg.remove("headers");
        }
        model_cfg.insert(
            "status".to_string(),
            Value::String(if m.enabled { "active" } else { "disabled" }.to_string()),
        );
        models_obj.insert(model_id.to_string(), serde_json::Value::Object(model_cfg));
    }
    for existing_id in existing_models.keys() {
        if !draft_model_ids.contains(existing_id) && !kept_model_ids.contains(existing_id) {
            models_obj.insert(existing_id.clone(), Value::Null);
        }
    }

    let mut provider_cfg =
        existing_provider.and_then(Value::as_object).cloned().unwrap_or_default();
    if !draft.display_name.trim().is_empty() {
        provider_cfg.insert(
            "name".to_string(),
            serde_json::Value::String(draft.display_name.trim().to_string()),
        );
    } else {
        provider_cfg.remove("name");
    }
    provider_cfg.insert("api".to_string(), serde_json::Value::String(base_url));
    if draft.api_protocols_edited {
        let enabled: Vec<_> = draft
            .api_protocols
            .iter()
            .copied()
            .filter(|protocol| *protocol != CustomProviderProtocol::Gemini)
            .collect();
        if enabled.is_empty() {
            return Err("请选择至少一种 API 协议".to_owned());
        }
        provider_cfg.insert(
            "api_protocols".into(),
            serde_json::json!({
                "enabled": enabled,
                "declared_on": chrono::Utc::now().date_naive().to_string(),
            }),
        );
    }
    provider_cfg.insert("models".to_string(), serde_json::Value::Object(models_obj));

    let mut provider_obj = serde_json::Map::new();
    provider_obj.insert(provider_id.clone(), serde_json::Value::Object(provider_cfg));

    let mut root = serde_json::Map::new();
    root.insert("providers".to_string(), serde_json::Value::Object(provider_obj));
    Ok((provider_id, serde_json::Value::Object(root)))
}

pub(crate) fn validate_model_drafts(
    models: &[crate::provider_state::CustomProviderModelDraft],
) -> Result<(), Feedback> {
    let mut ids = HashSet::new();
    for model in models {
        let model_id = model.model_id.trim();
        if model_id.is_empty() {
            continue;
        }
        if !ids.insert(model_id.to_string()) {
            return Err(Feedback::owned("模型 ID 重复：%s", vec![model_id.to_string()]));
        }
        let context = parse_limit_field(model_id, "上下文", &model.context_limit, false)?;
        parse_limit_field(model_id, "输入", &model.input_limit, false)?;
        let output = parse_limit_field(model_id, "输出", &model.output_limit, true)?;
        if let (Some(context), Some(output)) = (context, output)
            && output > context
        {
            return Err(Feedback::owned(
                "模型 %s 的输出限制不能超过上下文限制",
                vec![model_id.to_string()],
            ));
        }
    }
    Ok(())
}

fn parse_limit_field(
    model_id: &str,
    label: &str,
    value: &str,
    allow_zero: bool,
) -> Result<Option<u64>, Feedback> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let key = match (label, allow_zero) {
        ("上下文" | "context", _) => "模型 %s 的上下文限制必须是正整数",
        ("输入" | "input", _) => "模型 %s 的输入限制必须是正整数",
        (_, true) => "模型 %s 的输出限制必须是非负整数",
        (_, false) => "模型 %s 的输出限制必须是正整数",
    };
    let invalid = || Feedback::owned(key, vec![model_id.to_string()]);
    let parsed = value.parse::<u64>().map_err(|_| invalid())?;
    if !allow_zero && parsed == 0 {
        return Err(invalid());
    }
    Ok(Some(parsed))
}

fn update_limit_field(
    limit: &mut Map<String, Value>,
    existing_limit: Option<&Map<String, Value>>,
    key: &str,
    value: &str,
    allow_zero: bool,
) -> Result<(), String> {
    let parsed =
        parse_limit_field("当前模型", key, value, allow_zero).map_err(|e| e.to_string())?;
    if let Some(value) = parsed {
        limit.insert(key.to_string(), Value::Number(value.into()));
    } else if existing_limit.is_some_and(|existing| existing.contains_key(key)) {
        limit.insert(key.to_string(), Value::Null);
    } else {
        limit.remove(key);
    }
    Ok(())
}
