//! Exact endpoint grants and conversion capabilities for model execution.
use model_types::ApiInfo;
use model_protocol::generation::GenerationTransport;
use axum::http::StatusCode;
use provider_protocol_routes::{ConversionSupport, EndpointGrant, ProtocolRoute, RouteBinding, RouteCapability, RouteRequest, select_route};
use model_protocols::{ModelProtocol, ProtocolAuthentication, ProtocolEndpoint, ProtocolEvidence, ProtocolEvidenceKind, ProtocolModelScope};
#[derive(Clone, Copy)]
pub enum Execution {
    Relay,
    Aisdk,
}

pub fn configured_api_protocol(
    api: &ApiInfo,
) -> Result<ModelProtocol, StatusCode> {
    match api.adapter.trim() {
        "openai"
        | "openai-compatible"
        | "acp"
        | "agent-client-protocol"
        | "agent_client_protocol" => {
            if reqwest::Url::parse(&api.url)
                .is_ok_and(|url| url.path().trim_end_matches('/').ends_with("/responses"))
            {
                Ok(ModelProtocol::Responses)
            } else {
                Ok(ModelProtocol::Chat)
            }
        }
        "anthropic" => Ok(ModelProtocol::Messages),
        "openai-responses" => Ok(ModelProtocol::Responses),
        "google" => Ok(ModelProtocol::Gemini),
        _ => Err(StatusCode::UNPROCESSABLE_ENTITY),
    }
}

pub fn select_api(
    api: &ApiInfo,
    provider: &str,
    source: ModelProtocol,
    required: &[RouteCapability],
    available: &[RouteCapability],
    conversions: &[ConversionSupport<'_>],
    execution: Execution,
) -> Result<ProtocolRoute, provider_protocol_routes::RouteError> {
    use provider_protocol_routes::{RouteError, RouteRejection};
    let invalid = || RouteError { reasons: vec![RouteRejection::InvalidEndpoint] };
    let base = reqwest::Url::parse(api.url.trim()).map_err(|_| invalid())?;
    if !matches!(base.scheme(), "http" | "https")
        || !base.username().is_empty()
        || base.password().is_some()
        || base.fragment().is_some()
    {
        return Err(invalid());
    }
    let fallback;
    let endpoints = match api.protocols.as_deref() {
        Some(endpoints) => endpoints,
        None => {
            // Preserve the explicitly configured adapter/URL contract. Unknown SDK
            // identities never acquire an inferred OpenAI implementation.
            let protocol = configured_api_protocol(api)
                .map_err(|_| RouteError { reasons: vec![RouteRejection::UnknownProtocols] })?;
            fallback = vec![ProtocolEndpoint {
                protocol,
                url: protocol.url(&api.url, &api.id, false).map_err(|_| invalid())?.to_string(),
                deployment: api.url.clone(),
                authentication: default_authentication(protocol),
                models: ProtocolModelScope::Models { ids: vec![api.id.clone()] },
                evidence: vec![ProtocolEvidence {
                    kind: ProtocolEvidenceKind::Configuration,
                    source: "selected model API configuration".into(),
                    reference: "api.url and api.adapter".into(),
                    checked_at: chrono::Utc::now().date_naive().to_string(),
                }],
            }];
            &fallback
        }
    };
    if endpoints.is_empty() {
        return Err(RouteError { reasons: vec![RouteRejection::NoEndpoints] });
    }
    let same_origin = |endpoint: &&ProtocolEndpoint| {
        reqwest::Url::parse(&endpoint.url).is_ok_and(|url| url.origin() == base.origin())
    };
    let candidates: Vec<_> = endpoints.iter().filter(same_origin).collect();
    // An exact operation URL disambiguates deployments. A base URL can only
    // authorize one deployment on this origin, never union multiple accounts.
    let anchors: Vec<_> =
        candidates.iter().copied().filter(|endpoint| endpoint.url == base.as_str()).collect();
    let scope = if anchors.is_empty() { &candidates } else { &anchors };
    let deployment = scope
        .first()
        .ok_or_else(|| RouteError { reasons: vec![RouteRejection::EndpointNotGranted] })?
        .deployment
        .clone();
    if scope.iter().any(|endpoint| endpoint.deployment != deployment) {
        return Err(RouteError { reasons: vec![RouteRejection::WrongDeployment] });
    }
    let binding = RouteBinding {
        provider: provider.to_owned(),
        model: api.id.clone(),
        deployment,
        account: provider.to_owned(),
    };
    let grants: Vec<_> = candidates
        .into_iter()
        .filter(|endpoint| match execution {
            Execution::Relay => supported_authentication(&endpoint.authentication),
            Execution::Aisdk => {
                let suffix = match endpoint.protocol {
                    ModelProtocol::Chat => "/chat/completions",
                    ModelProtocol::Messages => "/messages",
                    ModelProtocol::Responses => "/responses",
                    ModelProtocol::Gemini => return false,
                };
                endpoint.authentication == default_authentication(endpoint.protocol)
                    && endpoint.url.ends_with(suffix)
            }
        })
        .map(|endpoint| EndpointGrant { binding: &binding, endpoint, capabilities: available })
        .collect();
    select_route(&RouteRequest {
        binding: &binding,
        source,
        required,
        endpoints: Some(endpoints),
        grants: &grants,
        conversions,
    })
}

pub fn default_authentication(protocol: ModelProtocol) -> ProtocolAuthentication {
    match protocol {
        ModelProtocol::Messages => {
            ProtocolAuthentication::ApiKeyHeader { name: "x-api-key".into() }
        }
        ModelProtocol::Gemini => {
            ProtocolAuthentication::ApiKeyHeader { name: "x-goog-api-key".into() }
        }
        _ => ProtocolAuthentication::Bearer {},
    }
}

pub fn is_openai_chat_responses_bridge(route: &ProtocolRoute) -> bool {
    route.binding.provider == "openai"
        && route.source == ModelProtocol::Chat
        && route.target == ModelProtocol::Responses
        && matches!(
            route.endpoint.url.as_str(),
            "https://api.openai.com/v1/responses"
                | crate::provider_transport::CODEX_OAUTH_RESPONSES_URL
        )
        && matches!(
            route.endpoint.authentication,
            ProtocolAuthentication::Bearer {} | ProtocolAuthentication::OAuthBearer {}
        )
}

pub fn is_openai_gemini_subscription_bridge(route: &ProtocolRoute) -> bool {
    route.binding.provider == "openai"
        && route.source == ModelProtocol::Gemini
        && route.target == ModelProtocol::Responses
        && route.endpoint.url == "https://api.openai.com/v1/responses"
        && matches!(route.endpoint.authentication, ProtocolAuthentication::Bearer {})
}

pub fn is_openai_chat_token_sharing_bridge(route: &ProtocolRoute) -> bool {
    cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && is_openai_chat_responses_bridge(route)
        && route.endpoint.url == "https://api.openai.com/v1/responses"
        && matches!(route.endpoint.authentication, ProtocolAuthentication::Bearer {})
}

pub fn is_openai_messages_token_sharing_bridge(route: &ProtocolRoute) -> bool {
    cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && route.binding.provider == "openai"
        && route.source == ModelProtocol::Messages
        && route.target == ModelProtocol::Responses
        && route.endpoint.url == "https://api.openai.com/v1/responses"
        && matches!(route.endpoint.authentication, ProtocolAuthentication::Bearer {})
}

fn supported_authentication(authentication: &ProtocolAuthentication) -> bool {
    match authentication {
        ProtocolAuthentication::None {}
        | ProtocolAuthentication::Bearer {}
        | ProtocolAuthentication::OAuthBearer {} => true,
        ProtocolAuthentication::ApiKeyHeader { name } => {
            matches!(name.to_ascii_lowercase().as_str(), "x-api-key" | "x-goog-api-key" | "api-key")
        }
        _ => false,
    }
}

pub fn relay_conversions(_codex: bool) -> [ConversionSupport<'static>; 12] {
    relay_conversions_for_request(false, false)
}

pub(super) fn relay_conversions_for_request(
    claude_messages: bool,
    ordinary_gemini_chat: bool,
) -> [ConversionSupport<'static>; 12] {
    use ModelProtocol as P;
    use RouteCapability as C;
    const BASIC: &[C] = &[C::Text, C::Tools, C::Streaming, C::StructuredOutput];
    const GEMINI_CHAT: &[C] = &[C::Text, C::Tools, C::Streaming, C::StructuredOutput];
    const CHAT_GEMINI_THINKING: &[C] =
        &[C::Text, C::Tools, C::Streaming, C::StructuredOutput, C::Thinking];
    const MESSAGES_RESPONSES: &[C] = &[
        C::Text,
        C::Tools,
        C::Streaming,
        C::StructuredOutput,
        C::Image,
        C::ThinkingReplay,
    ];
    const THINKING: &[C] = &[
        C::Text,
        C::Tools,
        C::Streaming,
        C::Image,
        C::Thinking,
        C::ThinkingReplay,
        C::StructuredOutput,
    ];
    [
        ConversionSupport { source: P::Messages, target: P::Chat, capabilities: THINKING },
        ConversionSupport { source: P::Responses, target: P::Chat, capabilities: THINKING },
        ConversionSupport { source: P::Gemini, target: P::Chat, capabilities: GEMINI_CHAT },
        ConversionSupport { source: P::Chat, target: P::Messages, capabilities: BASIC },
        ConversionSupport { source: P::Responses, target: P::Messages, capabilities: BASIC },
        ConversionSupport { source: P::Gemini, target: P::Messages, capabilities: BASIC },
        ConversionSupport { source: P::Chat, target: P::Responses, capabilities: BASIC },
        ConversionSupport {
            source: P::Messages,
            target: P::Responses,
            capabilities: if claude_messages { MESSAGES_RESPONSES } else { BASIC },
        },
        ConversionSupport { source: P::Gemini, target: P::Responses, capabilities: BASIC },
        ConversionSupport {
            source: P::Chat,
            target: P::Gemini,
            capabilities: if ordinary_gemini_chat { CHAT_GEMINI_THINKING } else { BASIC },
        },
        ConversionSupport { source: P::Messages, target: P::Gemini, capabilities: BASIC },
        ConversionSupport { source: P::Responses, target: P::Gemini, capabilities: BASIC },
    ]
}

pub(super) fn validate_chatgpt_plan(
    route: &ProtocolRoute,
    required: &[RouteCapability],
    streaming: bool,
    claude_messages: bool,
    managed_messages: bool,
) -> Result<(), StatusCode> {
    use RouteCapability as C;
    if route.target != ModelProtocol::Responses
        || (!streaming && !claude_messages)
        || (route.conversion_required
            && required.iter().any(|capability| {
                !matches!(capability, C::Text | C::Tools | C::Streaming)
                    && !(claude_messages
                        && matches!(capability, C::StructuredOutput | C::Image | C::ThinkingReplay))
                    && !(managed_messages && *capability == C::ThinkingReplay)
            }))
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok(())
}

pub(super) fn allows_no_reasoning(model: &model_types::Model) -> bool {
    model.capabilities.reasoning && model.capabilities.reasoning_options.as_ref().is_some_and(|options| {
        options.iter().any(|option| {
            matches!(option, model_types::ReasoningOption::Effort { values } if values.iter().any(|level| level == "none"))
        })
    })
}

pub fn select(
    model: &model_types::Model,
    source: ModelProtocol,
    required: &[RouteCapability],
    conversions: &[ConversionSupport<'_>],
    execution: Execution,
) -> Result<ProtocolRoute, StatusCode> {
    // Native catalogs preserve unknown media/tool declarations. Their existing
    // execution gate rejects explicit Unsupported values before SDK conversion.
    let catalog = model.capabilities.catalog_execution.as_ref();
    let input = match catalog {
        Some(catalog) => catalog.input.as_ref(),
        None => Some(&model.capabilities.input),
    };
    let available: Vec<_> = required
        .iter()
        .copied()
        .filter(|capability| match capability {
            RouteCapability::Tools => catalog
                .map_or(model.capabilities.toolcall, |catalog| !catalog.tool_calls_unsupported),
            RouteCapability::Thinking | RouteCapability::ThinkingReplay => {
                model.capabilities.reasoning
            }
            RouteCapability::Image => input.is_none_or(|input| input.image),
            RouteCapability::Audio => input.is_none_or(|input| input.audio),
            RouteCapability::Video => input.is_none_or(|input| input.video),
            RouteCapability::Pdf => input.is_none_or(|input| input.pdf),
            _ => true,
        })
        .collect();
    select_api(&model.api, &model.provider_id, source, required, &available, conversions, execution)
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)
}

pub fn required(body: &serde_json::Value, streaming: bool) -> Vec<RouteCapability> {
    use RouteCapability as C;
    let mut result = vec![C::Text];
    if streaming {
        result.push(C::Streaming);
    }
    fn add(result: &mut Vec<C>, capability: C) {
        if !result.contains(&capability) {
            result.push(capability);
        }
    }
    for key in ["tools", "tool_choice", "functions", "function_call"] {
        if body.get(key).is_some_and(|value| {
            !value.is_null() && value != &serde_json::json!([]) && value != "none"
        }) {
            add(&mut result, C::Tools);
        }
    }
    if body.get("thinking").is_some_and(|value| {
        !value.is_null() && value != &serde_json::Value::Bool(false) && value["type"] != "disabled"
    }) || body.get("reasoning").is_some_and(|value| {
        !value.is_null()
            && value != &serde_json::Value::Bool(false)
            && value != "none"
            && value["effort"] != "none"
            && value["enabled"] != false
    }) || body.get("reasoning_effort").is_some_and(|value| !value.is_null() && value != "none")
    {
        add(&mut result, C::Thinking);
    }
    if ["response_format", "output_config"].iter().any(|key| body.get(key).is_some())
        || body["text"].get("format").is_some_and(|format| format["type"] != "text")
    {
        add(&mut result, C::StructuredOutput);
    }
    // Gemini stores capabilities in generationConfig and Content.parts rather
    // than Chat messages. Extract these before selecting a native or converted route.
    let config = &body["generationConfig"];
    if config.get("thinkingConfig").is_some_and(|value| !value.is_null())
        && !model_protocol::gemini::thinking_disabled(body)
    {
        add(&mut result, C::Thinking);
    }
    if config["responseMimeType"] == "application/json"
        || config.get("responseSchema").is_some()
        || config.get("responseJsonSchema").is_some()
    {
        add(&mut result, C::StructuredOutput);
    }
    if body.get("toolConfig").is_some() {
        add(&mut result, C::Tools);
    }
    for content in body["contents"].as_array().into_iter().flatten() {
        for part in content["parts"].as_array().into_iter().flatten() {
            if part.get("functionCall").is_some() || part.get("functionResponse").is_some() {
                add(&mut result, C::Tools);
            }
            if part["thought"] == true || part.get("thoughtSignature").is_some() {
                add(&mut result, C::ThinkingReplay);
            }
            let media = part.get("inlineData").or_else(|| part.get("fileData"));
            if let Some(mime) = media.and_then(|data| data["mimeType"].as_str()) {
                match mime {
                    "application/pdf" => add(&mut result, C::Pdf),
                    mime if mime.starts_with("image/") => add(&mut result, C::Image),
                    mime if mime.starts_with("audio/") => add(&mut result, C::Audio),
                    mime if mime.starts_with("video/") => add(&mut result, C::Video),
                    _ => {}
                }
            }
        }
    }
    let messages = body
        .as_array()
        .or_else(|| body["messages"].as_array())
        .or_else(|| body["input"].as_array());
    for message in messages.into_iter().flatten() {
        if message.get("tool_calls").is_some()
            || matches!(message["role"].as_str(), Some("tool" | "function"))
            || matches!(message["type"].as_str(), Some("function_call" | "function_call_output"))
        {
            add(&mut result, C::Tools);
        }
        if message
            .get("reasoning_content")
            .is_some_and(|value| !value.is_null() && value.as_str() != Some(""))
            || message["type"] == "reasoning"
        {
            add(&mut result, C::ThinkingReplay);
        }
        for part in message["content"].as_array().into_iter().flatten() {
            match part["type"].as_str() {
                Some("thinking" | "redacted_thinking") => add(&mut result, C::ThinkingReplay),
                Some("tool_use" | "tool_result") => add(&mut result, C::Tools),
                Some("image" | "image_url" | "input_image") => add(&mut result, C::Image),
                Some("input_audio") => add(&mut result, C::Audio),
                Some("document") => add(&mut result, C::Pdf),
                _ => {}
            }
        }
    }
    result
}

/// Select a client's wire format from an explicit HTTP contract when its original
/// SDK identity is otherwise unknown. This never relabels that SDK or authorizes
/// a request: launch_route rechecks the real owner and complete capabilities.
pub fn client_protocol(
    api: &ApiInfo,
) -> Result<ModelProtocol, StatusCode> {
    if let Ok(protocol) = configured_api_protocol(api) {
        return Ok(protocol);
    }
    let endpoints = api.protocols.as_ref().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let mut preferred = Vec::new();
    for endpoint in endpoints.iter().filter(|endpoint| endpoint.url == api.url) {
        if !preferred.contains(&endpoint.protocol) {
            preferred.push(endpoint.protocol);
        }
    }
    for protocol in [
        ModelProtocol::Chat,
        ModelProtocol::Messages,
        ModelProtocol::Responses,
        ModelProtocol::Gemini,
    ] {
        if !preferred.contains(&protocol) {
            preferred.push(protocol);
        }
    }
    let capabilities = [RouteCapability::Text];
    for protocol in preferred {
        if select_api(
            api,
            "client-wire-contract",
            protocol,
            &capabilities,
            &capabilities,
            &[],
            Execution::Relay,
        )
        .is_ok()
        {
            return Ok(protocol);
        }
    }
    Err(StatusCode::UNPROCESSABLE_ENTITY)
}
