use model_catalog_types::{self as models, Model as RawModel, Provider as RawProvider};
use model_types::*;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default)]
pub struct State {
    pub providers: HashMap<String, Info>,
}

pub const DEFAULT_MODEL_CONTEXT_LIMIT: u64 = 200_000;
pub const DEFAULT_MODEL_INPUT_LIMIT: u64 = 200_000;
pub const DEFAULT_MODEL_OUTPUT_LIMIT: u64 = 4_096;

const LEGACY_MODEL_INPUT_LIMIT: u64 = 28_672;

pub fn resolve_model_limit(
    context: Option<u64>,
    input: Option<u64>,
    output: Option<u64>,
) -> ModelLimit {
    let known_context = context.filter(|value| *value > 0);
    let context = known_context.unwrap_or(DEFAULT_MODEL_CONTEXT_LIMIT);
    let output = output.unwrap_or(DEFAULT_MODEL_OUTPUT_LIMIT);
    let input = input
        .filter(|value| *value > 0)
        .map(|value| {
            if value == LEGACY_MODEL_INPUT_LIMIT && context >= DEFAULT_MODEL_CONTEXT_LIMIT {
                DEFAULT_MODEL_INPUT_LIMIT
            } else {
                value
            }
        })
        .unwrap_or_else(|| {
            known_context.map_or(DEFAULT_MODEL_INPUT_LIMIT, |context| {
                DEFAULT_MODEL_INPUT_LIMIT.min(input_window_from_context(context, output))
            })
        });

    ModelLimit { context, input: Some(input), output }
}

pub fn resolve_model_limit_with_base(
    context: Option<u64>,
    input: Option<u64>,
    output: Option<u64>,
    base: Option<&ModelLimit>,
) -> ModelLimit {
    let context_is_explicit = context.is_some_and(|value| value > 0);
    let resolved_context = context.or_else(|| base.map(|limit| limit.context));
    let resolved_output = output.or_else(|| base.map(|limit| limit.output));
    let inherited_input = context_is_explicit
        && base.is_some_and(|base_limit| {
            resolved_context.is_some_and(|value| value > base_limit.context)
                && input == base_limit.input
        });
    let base_input = if context_is_explicit { None } else { base.and_then(|limit| limit.input) };
    let resolved_input = input.filter(|_| !inherited_input).or(base_input);

    resolve_model_limit(resolved_context, resolved_input, resolved_output)
}

pub fn input_window_from_context(context: u64, max_output: u64) -> u64 {
    let available = context.saturating_sub(max_output);
    if available > 0 { available } else { context }
}

pub fn effective_input_window(limit: &ModelLimit) -> u64 {
    limit
        .input
        .filter(|value| *value > 0)
        .unwrap_or_else(|| limit.context.saturating_sub(limit.output))
}

pub fn is_default_model_limit(limit: &ModelLimit) -> bool {
    let defaults = resolve_model_limit(None, None, None);
    limit.context == defaults.context
        && limit.input == defaults.input
        && limit.output == defaults.output
}

pub fn default_model_capabilities() -> Capabilities {
    Capabilities {
        native_tool_search: false,
        catalog_execution: None,
        temperature: false,
        reasoning: false,
        reasoning_options: None,
        attachment: false,
        toolcall: true,
        input: CapabilityIO { text: true, audio: false, image: false, video: false, pdf: false },
        output: CapabilityIO { text: true, audio: false, image: false, video: false, pdf: false },
        interleaved: InterleavedCapability::Bool(false),
    }
}

pub fn catalog_reasoning_model_ids(providers: &HashMap<String, Info>) -> HashSet<String> {
    providers
        .values()
        .flat_map(|provider| provider.models.values())
        .filter(|model| model.capabilities.reasoning)
        .flat_map(|model| [model.id.clone(), model.api.id.clone()])
        .filter(|id| !id.is_empty())
        .collect()
}

pub fn resolve_model_capabilities(
    model_cfg: &Value,
    base: Option<&Capabilities>,
    catalog_reasoning: bool,
) -> Capabilities {
    let mut capabilities = base.cloned().unwrap_or_else(|| {
        let mut capabilities = default_model_capabilities();
        capabilities.reasoning = catalog_reasoning;
        capabilities
    });

    for (key, target) in [
        ("temperature", &mut capabilities.temperature),
        ("reasoning", &mut capabilities.reasoning),
        ("attachment", &mut capabilities.attachment),
        ("tool_call", &mut capabilities.toolcall),
    ] {
        if let Some(value) = model_cfg.get(key).and_then(Value::as_bool) {
            *target = value;
        }
    }

    if let Some(value) = model_cfg.get("native_tool_search") {
        capabilities.native_tool_search = value.as_bool().unwrap_or(false);
    }

    if let Some(options) = model_cfg.get("reasoning_options") {
        capabilities.reasoning_options =
            Some(serde_json::from_value(options.clone()).unwrap_or_default());
    }

    if let Some(modalities) = model_cfg.get("modalities").and_then(Value::as_object) {
        if let Some(input) = modalities.get("input").and_then(Value::as_array) {
            capabilities.input = capability_io_from_modalities(input);
        }
        if let Some(output) = modalities.get("output").and_then(Value::as_array) {
            capabilities.output = capability_io_from_modalities(output);
        }
    }

    if let Some(interleaved) = model_cfg.get("interleaved")
        && let Ok(interleaved) = serde_json::from_value(interleaved.clone())
    {
        capabilities.interleaved = interleaved;
    }

    capabilities
}

fn capability_io_from_modalities(modalities: &[Value]) -> CapabilityIO {
    let supports = |name: &str| modalities.iter().any(|item| item.as_str() == Some(name));
    CapabilityIO {
        text: supports("text"),
        audio: supports("audio"),
        image: supports("image"),
        video: supports("video"),
        pdf: supports("pdf"),
    }
}

pub fn normalize_adapter(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return default_adapter();
    }
    let lowered = trimmed.to_ascii_lowercase();
    match lowered.as_str() {
        "acp" | "agent-client-protocol" | "agent_client_protocol" => {
            "openai-compatible".to_string()
        }
        _ => trimmed.to_string(),
    }
}

pub fn apply_api_overrides(api: &mut ApiInfo, provider: &Value, model: Option<&Value>) {
    let model_provider = model.and_then(|value| value.get("provider"));
    let configured_url = model_provider
        .and_then(|value| value.get("api"))
        .and_then(Value::as_str)
        .or_else(|| model.and_then(|value| value.get("api")).and_then(Value::as_str))
        .or_else(|| provider.get("api").and_then(Value::as_str));
    let configured_adapter = model_provider
        .and_then(|value| value.get("adapter"))
        .and_then(Value::as_str)
        .or_else(|| provider.get("adapter").and_then(Value::as_str));
    if configured_url.is_some() || configured_adapter.is_some() {
        api.protocols = None;
    }
    if let Some(url) = configured_url {
        api.url = url.to_string();
    }
    if let Some(adapter) = configured_adapter {
        api.adapter = normalize_adapter(adapter);
    }
    let protocols = model
        .and_then(|value| value.get("protocols"))
        .filter(|value| !value.is_null())
        .or_else(|| {
            model_provider.and_then(|value| value.get("protocols")).filter(|value| !value.is_null())
        });
    if protocols.is_none() && apply_standard_provider_protocols(api, provider) {
        return;
    }
    let protocols = protocols.or_else(|| provider.get("protocols").filter(|value| !value.is_null()));
    if let Some(protocols) = protocols {
        match serde_json::from_value::<ApiInfo>(serde_json::json!({
            "id": api.id, "url": api.url, "adapter": api.adapter, "protocols": protocols
        })) {
            Ok(configured) => api.protocols = configured.protocols,
            Err(_) => {
                tracing::warn!("invalid configured protocol declaration; candidates disabled");
                api.protocols = Some(Vec::new());
            }
        }
    }
}

/// Resolve the standard operations declared for this exact provider base.
/// Bound connections call this with the already authorized API target.
pub fn apply_standard_provider_protocols(api: &mut ApiInfo, provider: &Value) -> bool {
    use model_protocols::{
        ModelProtocol, ProtocolAuthentication, ProtocolEndpoint, ProtocolEvidence,
        ProtocolEvidenceKind, ProtocolModelScope,
    };

    let Some(settings) = provider.get("api_protocols").filter(|value| !value.is_null()) else {
        return false;
    };
    let parse_base = |value: &str| url::Url::parse(value.trim().trim_end_matches('/')).ok();
    let Some(base) = provider.get("api").and_then(Value::as_str).and_then(parse_base) else {
        return false;
    };
    if parse_base(&api.url).as_ref() != Some(&base) {
        return false;
    }

    let endpoints = (|| {
        if !(base.scheme() == "https"
            || base.scheme() == "http"
                && matches!(base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return None;
        }
        let path = base.path().trim_end_matches('/');
        let path = if path.is_empty() { "/v1" } else { path };
        let path = ["/chat/completions", "/messages", "/responses"]
            .into_iter()
            .find_map(|suffix| path.strip_suffix(suffix))
            .unwrap_or(path);
        let protocols: Vec<ModelProtocol> =
            serde_json::from_value(settings.get("enabled")?.clone()).ok()?;
        let checked_at = settings.get("declared_on")?.as_str()?.trim();
        if checked_at.is_empty() {
            return None;
        }
        let mut endpoints = Vec::new();
        for protocol in protocols {
            let (suffix, authentication) = match protocol {
                ModelProtocol::Chat => ("/chat/completions", ProtocolAuthentication::Bearer {}),
                ModelProtocol::Messages => (
                    "/messages",
                    ProtocolAuthentication::ApiKeyHeader { name: "x-api-key".into() },
                ),
                ModelProtocol::Responses => ("/responses", ProtocolAuthentication::Bearer {}),
                ModelProtocol::Gemini => return None,
            };
            if endpoints.iter().any(|endpoint: &ProtocolEndpoint| endpoint.protocol == protocol) {
                continue;
            }
            let mut operation = base.clone();
            operation.set_path(&format!("{path}{suffix}"));
            endpoints.push(ProtocolEndpoint {
                protocol,
                url: operation.to_string(),
                deployment: base.to_string(),
                authentication,
                models: ProtocolModelScope::Models { ids: vec![api.id.clone()] },
                evidence: vec![ProtocolEvidence {
                    kind: ProtocolEvidenceKind::Configuration,
                    source: "provider configuration".into(),
                    reference: "api_protocols".into(),
                    checked_at: checked_at.into(),
                }],
            });
        }
        Some(endpoints)
    })();
    api.protocols = Some(endpoints.unwrap_or_default());
    true
}

pub fn from_models_dev_model(provider: &RawProvider, model: &RawModel) -> Model {
    let model_provider = model.provider.as_ref();
    let non_blank = |value: &str| !value.trim().is_empty();
    let explicit_adapter = model_provider
        .map(|value| value.adapter.as_str())
        .filter(|value| non_blank(value))
        .or_else(|| provider.adapter.as_deref().filter(|value| non_blank(value)));
    let adapter = if let Some(adapter) = explicit_adapter {
        normalize_adapter(adapter)
    } else if let Some(npm) = model_provider
        .and_then(|value| value.npm.as_deref())
        .filter(|value| non_blank(value))
        .or_else(|| provider.npm.as_deref().filter(|value| non_blank(value)))
    {
        match npm.trim() {
            "@ai-sdk/anthropic" => "anthropic".to_string(),
            "@ai-sdk/openai-compatible" => "openai-compatible".to_string(),
            "@ai-sdk/openai" => "openai-responses".to_string(),
            "@ai-sdk/google" => "google".to_string(),
            unsupported => {
                tracing::debug!(
                    npm = unsupported,
                    "unsupported catalog SDK: no verified runtime adapter mapping; preserving SDK identity"
                );
                unsupported.to_string()
            }
        }
    } else {
        default_adapter()
    };

    let api = ApiInfo {
        protocols: model
            .protocols
            .clone()
            .or_else(|| model_provider.and_then(|value| value.protocols.clone()))
            .or_else(|| {
                if provider.protocols.as_ref().is_some_and(Vec::is_empty) {
                    provider.protocols.clone()
                } else if model_provider.is_some_and(|value| {
                    value.api.is_some() || value.npm.is_some() || !value.adapter.trim().is_empty()
                }) {
                    None
                } else {
                    provider.protocols.clone()
                }
            }),
        id: model.id.clone(),
        url: model_provider
            .and_then(|value| value.api.clone())
            .or_else(|| provider.api.clone())
            .unwrap_or_default(),
        adapter: normalize_adapter(&adapter),
    };

    let cost = ModelCost {
        input: model.cost.as_ref().and_then(|c| c.input).unwrap_or(0.0),
        output: model.cost.as_ref().and_then(|c| c.output).unwrap_or(0.0),
        cache: ModelCostCache {
            read: model.cost.as_ref().and_then(|c| c.cache_read).unwrap_or(0.0),
            write: model.cost.as_ref().and_then(|c| c.cache_write).unwrap_or(0.0),
        },
        experimental_over_200k: model.cost.as_ref().and_then(|c| c.context_over_200k.as_ref()).map(
            |x| ModelCostOver200k {
                input: x.input,
                output: x.output,
                cache: ModelCostCache {
                    read: x.cache_read.unwrap_or(0.0),
                    write: x.cache_write.unwrap_or(0.0),
                },
            },
        ),
    };

    let modalities = model.modalities.as_ref();
    let input = CapabilityIO {
        text: modalities.is_some_and(|m| m.input.iter().any(|s| s == "text")),
        audio: modalities.is_some_and(|m| m.input.iter().any(|s| s == "audio")),
        image: modalities.is_some_and(|m| m.input.iter().any(|s| s == "image")),
        video: modalities.is_some_and(|m| m.input.iter().any(|s| s == "video")),
        pdf: modalities.is_some_and(|m| m.input.iter().any(|s| s == "pdf")),
    };
    let output = CapabilityIO {
        text: modalities.is_some_and(|m| m.output.iter().any(|s| s == "text")),
        audio: modalities.is_some_and(|m| m.output.iter().any(|s| s == "audio")),
        image: modalities.is_some_and(|m| m.output.iter().any(|s| s == "image")),
        video: modalities.is_some_and(|m| m.output.iter().any(|s| s == "video")),
        pdf: modalities.is_some_and(|m| m.output.iter().any(|s| s == "pdf")),
    };

    let interleaved =
        match model.interleaved.clone().unwrap_or(models::ModelInterleaved::Bool(false)) {
            models::ModelInterleaved::Bool(b) => InterleavedCapability::Bool(b),
            models::ModelInterleaved::Field { field } => InterleavedCapability::Field { field },
        };

    let limit = if modalities.is_some() && !(input.text && output.text) {
        ModelLimit {
            context: model.limit.context,
            input: model.limit.input,
            output: model.limit.output,
        }
    } else {
        resolve_model_limit(
            Some(model.limit.context),
            model.limit.input,
            (model.limit.output > 0).then_some(model.limit.output),
        )
    };

    Model {
        id: model.id.clone(),
        provider_id: provider.id.clone(),
        api,
        name: model.name.clone(),
        family: model.family.clone(),
        capabilities: Capabilities {
            native_tool_search: false,
            catalog_execution: None,
            temperature: model.temperature,
            reasoning: model.reasoning.unwrap_or_default(),
            reasoning_options: model.reasoning_options.clone(),
            attachment: model.attachment,
            toolcall: model.tool_call.unwrap_or(false),
            input,
            output,
            interleaved,
        },
        cost,
        limit,
        status: model.status.clone().unwrap_or_else(|| "active".to_string()),
        headers: model.headers.clone().unwrap_or_default(),
        options: model.options.clone(),
        release_date: model.release_date.clone(),
        variants: model.variants.clone().unwrap_or_default(),
    }
}

pub fn from_models_dev_provider(provider: RawProvider) -> Info {
    let models = provider
        .models
        .values()
        .map(|m| (m.id.clone(), from_models_dev_model(&provider, m)))
        .collect::<HashMap<_, _>>();

    Info {
        id: provider.id.clone(),
        source: ProviderSource::Custom,
        name: provider.name.clone(),
        env: provider.env.clone(),
        key: None,
        options: HashMap::new(),
        models,
    }
}

pub fn as_string_map(v: &Value) -> HashMap<String, String> {
    v.as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect::<HashMap<_, _>>()
        })
        .unwrap_or_default()
}

pub fn builtin_model_limit(_provider_id: &str, _model_id: &str) -> Option<(u64, u64, Option<u64>)> {
    None
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod state_tests;

#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;
