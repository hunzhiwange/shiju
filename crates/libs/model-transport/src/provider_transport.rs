//! Provider request orchestration after the host validates its current relay scope.
use crate::credential::{BoundCredential, CredentialSource};
use agent_provider::provider;
use axum::{body::Body, http::StatusCode, response::Response};
use model_protocol::endpoint_urls::{official_alibaba_messages_url, official_deepseek_messages_url};
use model_protocols::ModelProtocol as P;
use model_relay_state::{ConnectionRelayIdentity, References, RelayIdentity};
use provider_protocol_routes::RouteCapability as C;
use tokio_util::sync::CancellationToken;

/// Attribute OpenRouter requests to this application.
pub fn apply_openrouter_attribution(headers: &mut reqwest::header::HeaderMap) {
    use reqwest::header::HeaderValue;

    headers.insert("http-referer", HeaderValue::from_static("https://github.com/hunzhiwange/shiju"));
    headers.insert("x-title", HeaderValue::from_static("ShiJu"));
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static BEDROCK_KEY_FIXTURE: (String, std::net::SocketAddr);
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_bedrock_key<T>(
    base: &str,
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    BEDROCK_KEY_FIXTURE.scope((base.to_owned(), address), test).await
}

#[cfg(feature = "test-support")]
pub fn use_loopback_bedrock_key(url: &mut reqwest::Url) {
    if let Ok((base, address)) = BEDROCK_KEY_FIXTURE.try_with(Clone::clone) {
        assert!(
            matches!(url.as_str().strip_prefix(base.as_str()), Some("/models" | "/chat/completions")),
            "unexpected Bedrock request outside the fixture region",
        );
        *url = reqwest::Url::parse(&format!("http://{address}{}", url.path())).unwrap();
    }
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static STEPFUN_FIXTURE: (&'static str, std::net::SocketAddr);
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_stepfun<T>(
    base: &'static str,
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    STEPFUN_FIXTURE.scope((base, address), test).await
}

#[cfg(feature = "test-support")]
pub fn use_loopback_stepfun(url: &mut reqwest::Url) {
    if let Ok((base, address)) = STEPFUN_FIXTURE.try_with(|target| *target)
        && matches!(url.host_str(), Some("api.stepfun.com" | "api.stepfun.ai"))
    {
        assert!(matches!(url.as_str().strip_prefix(base), Some("/models" | "/chat/completions")));
        *url = reqwest::Url::parse(&format!("http://{address}{}", url.path())).unwrap();
    }
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static KUAE_CODING_FIXTURE_ORIGIN: reqwest::Url;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_kuae_coding<T>(
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    let origin = reqwest::Url::parse(&format!("http://{address}")).unwrap();
    KUAE_CODING_FIXTURE_ORIGIN.scope(origin, test).await
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static AZURE_ENTRA_FIXTURE_ORIGIN: reqwest::Url;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_azure_entra<T>(
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    let origin = reqwest::Url::parse(&format!("http://{address}")).unwrap();
    AZURE_ENTRA_FIXTURE_ORIGIN.scope(origin, test).await
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static RESPONSES_API_FIXTURE_ORIGIN: reqwest::Url;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_chatgpt<T>(
    address: std::net::SocketAddr,
    request: impl std::future::Future<Output = Result<T, StatusCode>>,
) -> Result<T, StatusCode> {
    if !address.ip().is_loopback() || address.port() == 0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let origin = reqwest::Url::parse(&format!("http://{address}"))
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    RESPONSES_API_FIXTURE_ORIGIN.scope(origin, request).await
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static OPENCODE_GO_FIXTURE_ORIGIN: reqwest::Url;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_opencode_go<T>(
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    let origin = reqwest::Url::parse(&format!("http://{address}")).unwrap();
    OPENCODE_GO_FIXTURE_ORIGIN.scope(origin, test).await
}

#[cfg(feature = "test-support")]
pub fn use_loopback_opencode_go(url: &mut reqwest::Url) {
    if let Ok(mut origin) = OPENCODE_GO_FIXTURE_ORIGIN.try_with(Clone::clone) {
        origin.set_path(url.path());
        origin.set_query(url.query());
        *url = origin;
    }
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static OPENCODE_CONSOLE_FIXTURE_ORIGIN: reqwest::Url;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_opencode_console<T>(
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    let origin = reqwest::Url::parse(&format!("http://{address}")).unwrap();
    OPENCODE_CONSOLE_FIXTURE_ORIGIN.scope(origin, test).await
}

#[cfg(feature = "test-support")]
pub fn use_loopback_opencode_console(url: &mut reqwest::Url) {
    if let Ok(mut origin) = OPENCODE_CONSOLE_FIXTURE_ORIGIN.try_with(Clone::clone) {
        origin.set_path(url.path());
        origin.set_query(url.query());
        *url = origin;
    }
}

#[path = "kimi_code_transport.rs"]
mod kimi_code;

#[cfg(feature = "test-support")]
tokio::task_local! {
    static KIMI_CODE_FIXTURE_ORIGIN: reqwest::Url;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_kimi_code<T>(
    address: std::net::SocketAddr,
    request: impl std::future::Future<Output = Result<T, StatusCode>>,
) -> Result<T, StatusCode> {
    if !address.ip().is_loopback() || address.port() == 0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let origin = reqwest::Url::parse(&format!("http://{address}"))
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    KIMI_CODE_FIXTURE_ORIGIN.scope(origin, request).await
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static MINIMAX_TOKEN_FIXTURE: (reqwest::Url, reqwest::Url);
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_minimax_token<T>(
    base: &str,
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    let base = reqwest::Url::parse(base).unwrap();
    let fixture = reqwest::Url::parse(&format!("http://{address}")).unwrap();
    MINIMAX_TOKEN_FIXTURE.scope((base, fixture), test).await
}

#[cfg(feature = "test-support")]
pub fn use_loopback_minimax_token(url: &mut reqwest::Url) {
    let _ = MINIMAX_TOKEN_FIXTURE.try_with(|(base, fixture)| {
        if url.origin() == base.origin() && url.path().starts_with("/anthropic/v1/") {
            let mut origin = fixture.clone();
            origin.set_path(url.path());
            origin.set_query(url.query());
            *url = origin;
        }
    });
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static ALIBABA_CODING_FIXTURE_ORIGIN: reqwest::Url;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_alibaba_coding<T>(
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    let origin = reqwest::Url::parse(&format!("http://{address}")).unwrap();
    ALIBABA_CODING_FIXTURE_ORIGIN.scope(origin, test).await
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static SCNET_TOKEN_FIXTURE_ORIGIN: reqwest::Url;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_scnet_token<T>(
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    let origin = reqwest::Url::parse(&format!("http://{address}")).unwrap();
    SCNET_TOKEN_FIXTURE_ORIGIN.scope(origin, test).await
}

#[cfg(feature = "test-support")]
pub fn use_loopback_scnet_token(url: &mut reqwest::Url) {
    if matches!(
        url.as_str().strip_prefix(crate::credential::SCNET_TOKEN_BASE),
        Some("/chat/completions" | "/models")
    ) && let Ok(mut origin) = SCNET_TOKEN_FIXTURE_ORIGIN.try_with(Clone::clone)
    {
        origin.set_path(url.path());
        *url = origin;
    }
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static VOLCENGINE_CODING_FIXTURE_ORIGIN: reqwest::Url;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_volcengine_coding<T>(
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    let origin = reqwest::Url::parse(&format!("http://{address}")).unwrap();
    VOLCENGINE_CODING_FIXTURE_ORIGIN.scope(origin, test).await
}

#[cfg(feature = "test-support")]
pub fn use_loopback_volcengine_coding(url: &mut reqwest::Url) {
    if matches!(
        url.as_str().strip_prefix(crate::credential::VOLCENGINE_CODING_BASE),
        Some("/chat/completions" | "/models")
    ) && let Ok(mut origin) = VOLCENGINE_CODING_FIXTURE_ORIGIN.try_with(Clone::clone)
    {
        origin.set_path(url.path());
        *url = origin;
    }
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static ALIBABA_TOKEN_FIXTURE: (reqwest::Url, reqwest::Url);
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_alibaba_token<T>(
    base: &str,
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    let base = reqwest::Url::parse(base).unwrap();
    let fixture = reqwest::Url::parse(&format!("http://{address}")).unwrap();
    ALIBABA_TOKEN_FIXTURE.scope((base, fixture), test).await
}

#[cfg(feature = "test-support")]
pub fn use_loopback_alibaba_token(url: &mut reqwest::Url) {
    let _ = ALIBABA_TOKEN_FIXTURE.try_with(|(base, fixture)| {
        if url.origin() == base.origin()
            && matches!(
                url.path(),
                "/compatible-mode/v1/models" | "/compatible-mode/v1/chat/completions"
            )
        {
            let mut fixture = fixture.clone();
            fixture.set_path(url.path());
            *url = fixture;
        }
    });
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static TENCENT_CODING_FIXTURE_ORIGIN: reqwest::Url;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_tencent_coding<T>(
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    let origin = reqwest::Url::parse(&format!("http://{address}")).unwrap();
    TENCENT_CODING_FIXTURE_ORIGIN.scope(origin, test).await
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static TENCENT_TOKEN_FIXTURE: (&'static str, std::net::SocketAddr);
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_tencent_token<T>(
    base: &'static str,
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    TENCENT_TOKEN_FIXTURE.scope((base, address), test).await
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static VERTEX_EXPRESS_FIXTURE: std::net::SocketAddr;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback_vertex_express<T>(
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    VERTEX_EXPRESS_FIXTURE.scope(address, test).await
}

pub const CODEX_OAUTH_RESPONSES_URL: &str = "https://chatgpt.com/backend-api/codex/responses";

pub struct BoundRequest<'a> {
    pub path: &'a str,
    pub body: &'a [u8],
    /// Selected by the session owner, outside the client payload.
    pub claude_responses_effort: Option<&'a str>,
}

pub struct ProviderTransport {
    client: reqwest::Client,
    references: std::sync::Arc<References>,
    inline_chat_history: std::sync::Arc<model_protocol::responses_history::Store>,
}
impl ProviderTransport {
    pub fn new() -> Result<Self, reqwest::Error> {
        Ok(Self {
            // The relay times SSE events. A client-wide deadline would also cut off active streams.
            client: crate::upstream::upstream_http_client_builder_without_total_timeout().build()?,
            references: Default::default(),
            inline_chat_history: Default::default(),
        })
    }
    #[cfg(feature = "test-support")]
    pub fn with_test_client(client: reqwest::Client) -> Self {
        Self { client, references: Default::default(), inline_chat_history: Default::default() }
    }

    pub async fn execute(
        &self,
        identity: &RelayIdentity,
        path: &str,
        body: &[u8],
        cancel: CancellationToken,
    ) -> Result<Response, StatusCode> {
        validate_path(path)?;
        let info = provider::get_provider(&identity.provider)
            .await
            .map_err(|_| StatusCode::FORBIDDEN)?
            .ok_or(StatusCode::FORBIDDEN)?;
        // The legacy path still requires an exact catalog key.
        let model = info.models.get(&identity.model).ok_or(StatusCode::FORBIDDEN)?;
        if info.id != identity.provider || model.provider_id != identity.provider {
            return Err(StatusCode::FORBIDDEN);
        }
        let request = BoundRequest { path, body, claude_responses_effort: None };
        self.execute_model(identity, model, CredentialSource::Legacy(&info), request, cancel).await
    }

    pub async fn execute_bound(
        &self,
        identity: &ConnectionRelayIdentity,
        model: &model_types::Model,
        credential: &BoundCredential,
        path: &str,
        body: &[u8],
        cancel: CancellationToken,
    ) -> Result<Response, StatusCode> {
        let request = BoundRequest { path, body, claude_responses_effort: None };
        self.execute_bound_request(identity, model, credential, request, cancel).await
    }

    pub async fn execute_bound_request(
        &self,
        identity: &ConnectionRelayIdentity,
        model: &model_types::Model,
        credential: &BoundCredential,
        request: BoundRequest<'_>,
        cancel: CancellationToken,
    ) -> Result<Response, StatusCode> {
        if credential.vertex_target().is_some_and(|target| target.model() != model.api.id)
            || credential.azure_deployment().is_some_and(|deployment| model.api.id != deployment)
            || model.provider_id != identity.relay.provider
            || model.id != identity.relay.model
            || model.status != "active"
            || !model.connection().is_some_and(|connection| {
                connection.id == identity.connection_id && connection.revision == identity.revision
            })
        {
            use crate::relay_diagnostics::{self, Phase, Rejection};
            relay_diagnostics::reject(
                &identity.relay, Phase::Request, Rejection::BoundTransport, StatusCode::FORBIDDEN,
            );
            return Err(StatusCode::FORBIDDEN);
        }
        validate_path(request.path)?;
        self.execute_model(
            &identity.relay,
            model,
            CredentialSource::Bound(credential),
            request,
            cancel,
        )
        .await
    }

    async fn execute_model(
        &self,
        identity: &RelayIdentity,
        model: &model_types::Model,
        credential: CredentialSource<'_>,
        request: BoundRequest<'_>,
        cancel: CancellationToken,
    ) -> Result<Response, StatusCode> {
        if cancel.is_cancelled() {
            return Err(StatusCode::REQUEST_TIMEOUT);
        }
        let BoundRequest { path, body, claude_responses_effort } = request;
        let chatgpt_plan = credential.is_chatgpt_plan();
        let claude_session = identity.session.ends_with(":claude");
        let gemini_request = path.starts_with("/v1beta/");
        let gemini_streaming = path == "/v1beta/streamGenerateContent";

        if matches!(path, "/v1beta/models" | "/v1beta/model") {
            let capabilities = [C::Text, C::Streaming];
            let conversions = crate::routing_selection::relay_conversions(false);
            let route = crate::routing_selection::select(
                model,
                P::Gemini,
                &capabilities,
                &conversions,
                crate::routing_selection::Execution::Relay,
            )?;
            let url = reqwest::Url::parse(&route.endpoint.url)
                .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
            credential.headers(&route.endpoint, &url)?;
            let methods = if chatgpt_plan {
                &["streamGenerateContent"][..]
            } else {
                &["generateContent", "streamGenerateContent"][..]
            };
            let metadata = serde_json::json!({"name":format!("models/{}",identity.model),"baseModelId":identity.model,"version":"relay","displayName":identity.model,"inputTokenLimit":model.limit.input.unwrap_or(model.limit.context),"outputTokenLimit":model.limit.output,"supportedGenerationMethods":methods});
            let output = if path == "/v1beta/models" {
                serde_json::json!({"models":[metadata]})
            } else {
                metadata
            };
            return Response::builder()
                .header("content-type", "application/json")
                .body(Body::from(output.to_string()))
                .map_err(|_| StatusCode::BAD_GATEWAY);
        }
        let messages_request = path == "/v1/messages";
        let claude_messages = claude_session && messages_request && identity.provider == "openai";
        let amp_messages = messages_request && identity.session.ends_with(":amp-acp");
        let managed_messages = amp_messages || (messages_request && identity.session.ends_with(":nova"));
        let responses_request = path == "/v1/responses";
        let source = if gemini_request {
            P::Gemini
        } else if messages_request {
            P::Messages
        } else if responses_request {
            P::Responses
        } else {
            P::Chat
        };
        let mut input: serde_json::Value =
            serde_json::from_slice(body).map_err(|_| StatusCode::BAD_REQUEST)?;
        let antigravity = gemini_request && identity.session.ends_with(":antigravity");
        if antigravity && let Some(config) = input.get_mut("generationConfig") {
            let config = config.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
            // agy computes these defaults from its native model catalog. The
            // gateway-selected deployment owns the output limit and reasoning.
            if let Some(max) = config.get_mut("maxOutputTokens")
                && model.limit.output > 0
                && max.as_u64().is_some_and(|count| count > model.limit.output)
            {
                *max = model.limit.output.into();
            }
            if !model.capabilities.reasoning
                || crate::routing_selection::client_protocol(&model.api).ok() != Some(P::Gemini)
                || chatgpt_plan
            {
                config.remove("thinkingConfig");
            }
        }
        let managed_messages_token_sharing = managed_messages && chatgpt_plan
            && cfg!(all(target_os = "macos", target_arch = "aarch64"));
        if amp_messages && managed_messages_token_sharing && model.capabilities.reasoning {
            // The fixed Worker enables Claude thinking by default. Let the bound
            // Responses model choose its default effort and preserve replay blocks.
            let thinking = &input["thinking"];
            let worker_default = thinking.as_object().is_some_and(|settings| {
                match thinking["type"].as_str() {
                    Some("adaptive") => settings.len() == 1,
                    Some("enabled") => settings.len() == 2
                        && thinking["budget_tokens"].as_u64().is_some_and(|budget| {
                            budget >= 1024 && input["max_tokens"].as_u64().is_some_and(|max| budget < max)
                        }),
                    _ => false,
                }
            });
            if worker_default {
                input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?.remove("thinking");
            }
        }
        let kimi_effort = if credential.is_kimi_code() {
            kimi_code::effort(&input, source, model)?
        } else {
            None
        };
        let streaming_requested =
            if gemini_request { gemini_streaming } else { input["stream"] == true };
        let grok_chat = source == P::Chat && identity.session.ends_with(":grok");
        let goose_chat = source == P::Chat && identity.session.ends_with(":goose");
        let dirac_chat = source == P::Chat && identity.session.ends_with(":dirac");
        let managed_dirac_chat = dirac_chat && cfg!(all(target_os = "macos", target_arch = "aarch64"));
        let hermes_chat = source == P::Chat && identity.session.ends_with(":hermes");
        let iflow_chat = source == P::Chat && identity.session.ends_with(":iflow");
        let kilocode_chat = source == P::Chat && identity.session.ends_with(":kilocode");
        let qoder_chat = source == P::Chat && identity.session.ends_with(":qoder");
        let named_tool_chat = source == P::Chat
            && (identity.session.ends_with(":autohand") || identity.session.ends_with(":deepagents"));
        let qwen_chat = source == P::Chat && identity.session.ends_with(":qwen");
        let junie_chat = source == P::Chat && identity.session.ends_with(":junie");
        let omp_chat = source == P::Chat && identity.session.ends_with(":omp");
        // These Chat clients express Responses effort as a separate Chat field.
        let managed_chat_effort = if (goose_chat || grok_chat || kilocode_chat || managed_dirac_chat || omp_chat)
            && chatgpt_plan
            && cfg!(all(target_os = "macos", target_arch = "aarch64"))
        {
            input
                .as_object_mut()
                .ok_or(StatusCode::BAD_REQUEST)?
                .remove("reasoning_effort")
                .map(|value| value.as_str().map(str::to_owned).ok_or(StatusCode::UNPROCESSABLE_ENTITY))
                .transpose()?
        } else {
            None
        };
        let required = crate::routing_selection::required(
            &input,
            streaming_requested
                || ((named_tool_chat || hermes_chat || iflow_chat || qwen_chat || junie_chat)
                    && chatgpt_plan),
        );
        let ordinary_gemini_chat = source == P::Chat
            && identity.session.ends_with(":ordinary")
            && model.api.adapter == "google"
            && matches!(&credential, CredentialSource::Bound(_));
        let conversions = crate::routing_selection::relay_conversions_for_request(
            claude_messages || managed_messages_token_sharing,
            ordinary_gemini_chat,
        );
        let route = crate::routing_selection::select(
            model,
            source,
            &required,
            &conversions,
            crate::routing_selection::Execution::Relay,
        )
        .inspect_err(|status| {
            if amp_messages && managed_messages_token_sharing {
                tracing::debug!(status = status.as_u16(), ?required, "Amp subscription route rejected");
            }
        })?;
        let native_gemini = source == P::Gemini && !route.conversion_required;
        let native_responses = source == P::Responses && !route.conversion_required;
        let native = source == P::Messages && !route.conversion_required;
        let gemini_shadow = if ordinary_gemini_chat && route.target == P::Gemini {
            use std::sync::{Arc, LazyLock};
            use model_protocol::gemini_shadow::{Context, Store};
            static STORE: LazyLock<Arc<Store>> = LazyLock::new(Arc::default);
            let connection = model.connection().ok_or(StatusCode::FORBIDDEN)?;
            Some(Context {
                store: Arc::clone(&STORE),
                scope: model_relay_state::ReferenceScope(identity.clone()),
                session: serde_json::json!([
                    connection.id, connection.revision, route.endpoint.url,
                ]).to_string(),
                cancelled: cancel.clone(),
            })
        } else {
            None
        };
        let mut url = reqwest::Url::parse(&route.endpoint.url)
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
        let vertex = match &credential {
            CredentialSource::Bound(bound) => bound.vertex_target(),
            CredentialSource::Legacy(_) => None,
        };
        if let Some(target) = vertex {
            url = target.url(streaming_requested);
        } else if route.target == P::Gemini && streaming_requested {
            let path = url
                .path()
                .strip_suffix(":generateContent")
                .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
            let path = format!("{path}:streamGenerateContent");
            url.set_path(&path);
            url.query_pairs_mut().append_pair("alt", "sse");
        }
        let mut headers = credential.headers(&route.endpoint, &url).inspect_err(|status| {
            if let Some(subscription) = credential.responses_subscription() {
                tracing::warn!(
                    subscription,
                    status = status.as_u16(),
                    "Subscription Responses endpoint authorization failed"
                );
            }
        })?;
        if identity.provider == "openrouter"
            && route.target == P::Chat
            && matches!(&credential, CredentialSource::Bound(_))
        {
            apply_openrouter_attribution(&mut headers);
        }
        if credential.is_copilot() {
            crate::copilot_transport::Context::new(&input).apply_headers(&mut headers);
        }
        let codex_quota = credential.codex_quota();
        let official_responses = route.target == P::Responses
            && url.as_str() == "https://api.openai.com/v1/responses";
        let claude_codex_oauth = claude_messages
            && route.target == P::Responses
            && url.as_str() == CODEX_OAUTH_RESPONSES_URL;
        if claude_codex_oauth && codex_quota.is_none() {
            return Err(StatusCode::FORBIDDEN);
        }
        let claude_subscription = claude_codex_oauth
            || (claude_messages && chatgpt_plan && official_responses);
        let managed_messages_subscription = managed_messages_token_sharing
            && crate::routing_selection::is_openai_messages_token_sharing_bridge(&route);
        let messages_subscription = claude_subscription || managed_messages_subscription;
        let cursor_subscription = identity.session.ends_with(":cursor")
            && (chatgpt_plan || codex_quota.is_some())
            && crate::routing_selection::is_openai_chat_responses_bridge(&route);
        let openclaw_chat = source == P::Chat && identity.session.ends_with(":openclaw");
        let openclaw_chat_subscription = openclaw_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        let codebuddy_chat = source == P::Chat && identity.session.ends_with(":codebuddy");
        let codebuddy_subscription = codebuddy_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if codebuddy_chat && route.conversion_required && !codebuddy_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        if codebuddy_subscription {
            prepare_codebuddy_subscription(&mut input)?;
        }
        if openclaw_chat && route.conversion_required && !openclaw_chat_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        let dimcode_chat = source == P::Chat && identity.session.ends_with(":dimcode");
        let dimcode_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && dimcode_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if dimcode_chat && route.conversion_required && !dimcode_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        let glm_chat = source == P::Chat && identity.session.ends_with(":glm-acp-agent");
        let glm_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && glm_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if glm_chat && route.conversion_required && !glm_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        let grok_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && grok_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if grok_chat && route.conversion_required && !grok_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        if grok_subscription {
            prepare_grok_subscription(&mut input, &identity.model)?;
        }
        let corust_chat = source == P::Chat && identity.session.ends_with(":corust-agent");
        let harn_chat = source == P::Chat && identity.session.ends_with(":harn");
        let native_chat = corust_chat || harn_chat || junie_chat || omp_chat || (source == P::Chat
            && [":aionrs", ":cortex-code", ":mimo-code", ":poolside", ":sigit", ":stakpak", ":vtcode"]
                .into_iter()
                .any(|suffix| identity.session.ends_with(suffix)));
        let native_chat_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && native_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if native_chat && route.conversion_required && !native_chat_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        let omp_subscription = omp_chat && native_chat_subscription;
        // The subscription relay already disables storage. OMP explicitly sends store=false.
        if omp_subscription
            && let Some(store) = input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?.remove("store")
            && store != false
        {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let vtcode_subscription = native_chat_subscription && identity.session.ends_with(":vtcode");
        if vtcode_subscription {
            prepare_vtcode_subscription(&mut input)?;
        }
        let stakpak_subscription = native_chat_subscription && identity.session.ends_with(":stakpak");
        // The reviewed Stakpak profile sends a fixed temperature. Responses chooses sampling.
        if stakpak_subscription
            && let Some(temperature) = input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?.remove("temperature")
            && temperature.as_f64() != Some(0.0)
        {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let poolside_subscription = native_chat_subscription && identity.session.ends_with(":poolside");
        if poolside_subscription {
            prepare_poolside_subscription(&mut input)?;
        }
        let junie_subscription = junie_chat && native_chat_subscription;
        if junie_subscription {
            prepare_junie_subscription(&mut input)?;
        }
        let harn_subscription = harn_chat && native_chat_subscription;
        if harn_subscription {
            normalize_named_tool_results(&mut input, None)?;
        }
        let corust_subscription = corust_chat && native_chat_subscription;
        // The reviewed Corust OneRouter client always sends this sampling default.
        if corust_subscription
            && let Some(temperature) = input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?.remove("temperature")
            && temperature.as_f64() != Some(0.5)
        {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let droid_chat = source == P::Chat && identity.session.ends_with(":droid");
        let droid_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && droid_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if droid_chat && route.conversion_required && !droid_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        if droid_subscription
            && let Some(temperature) = input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?.remove("temperature")
            && temperature.as_f64() != Some(1.0)
        {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let goose_subscription = goose_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if goose_chat && (route.conversion_required || managed_chat_effort.is_some()) && !goose_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        let dirac_subscription = managed_dirac_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if dirac_chat && (route.conversion_required || managed_chat_effort.is_some()) && !dirac_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        let hermes_subscription = hermes_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if hermes_chat && route.conversion_required && !hermes_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        if hermes_subscription {
            prepare_named_tool_result_subscription(&mut input, None)?;
        }
        let iflow_subscription = iflow_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if iflow_chat && route.conversion_required && !iflow_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        if iflow_subscription {
            prepare_iflow_subscription(&mut input)?;
        }
        let gemini_subscription = (identity.session.ends_with(":gemini") || antigravity)
            && chatgpt_plan
            && crate::routing_selection::is_openai_gemini_subscription_bridge(&route);
        if gemini_request && (identity.session.ends_with(":gemini") || antigravity)
            && matches!(&credential, CredentialSource::Bound(_))
            && route.conversion_required && !gemini_subscription
        {
            return Err(StatusCode::FORBIDDEN);
        }
        let kilocode_subscription = kilocode_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if kilocode_chat
            && (route.conversion_required || managed_chat_effort.is_some())
            && !kilocode_subscription
        {
            return Err(StatusCode::FORBIDDEN);
        }
        let qoder_subscription = qoder_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if qoder_chat && route.conversion_required && !qoder_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        let qwen_subscription = qwen_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if qwen_chat && route.conversion_required && !qwen_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        let trae_chat = source == P::Chat && identity.session.ends_with(":trae");
        let trae_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && trae_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if trae_chat && route.conversion_required && !trae_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        if trae_subscription {
            prepare_trae_subscription(&mut input)?;
        }
        let named_tool_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && named_tool_chat
            && chatgpt_plan
            && crate::routing_selection::is_openai_chat_token_sharing_bridge(&route);
        if named_tool_chat && route.conversion_required && !named_tool_subscription {
            return Err(StatusCode::FORBIDDEN);
        }
        if named_tool_subscription {
            prepare_named_tool_result_subscription(
                &mut input,
                identity.session.ends_with(":deepagents").then_some("deepagents"),
            )?;
        }
        let inline_chat_subscription =
            cursor_subscription || gemini_subscription || openclaw_chat_subscription || codebuddy_subscription
                || droid_subscription || goose_subscription || hermes_subscription || iflow_subscription
                || kilocode_subscription || qoder_subscription || qwen_subscription || trae_subscription
                || named_tool_subscription || dimcode_subscription || dirac_subscription || glm_subscription
                || grok_subscription || native_chat_subscription;
        let auggie_subscription = identity.session.ends_with(":auggie")
            && (chatgpt_plan || codex_quota.is_some())
            && crate::routing_selection::is_openai_chat_responses_bridge(&route);
        if matches!(&credential, CredentialSource::Bound(_))
            && identity.session.ends_with(":auggie")
            && route.conversion_required
            && !auggie_subscription
        {
            return Err(StatusCode::FORBIDDEN);
        }
        if let Some(quota) = codex_quota {
            crate::quota_gate::admit(quota)?;
            if !claude_codex_oauth
                && (!(native_responses || cursor_subscription || auggie_subscription) || !streaming_requested)
            {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
        }
        // These ACP clients use the public Responses schema with inline history.
        // Managed Codex accounts need the same normalization as token sharing.
        let agent = identity.session.rsplit_once(':').map(|(_, agent)| agent);
        let responses_acp = matches!(
            agent,
            Some("copilot" | "kiro" | "kimi" | "opencode" | "pi" | "snow" | "vibe")
        );
        let normalize_responses =
            native_responses && (chatgpt_plan || (responses_acp && codex_quota.is_some()));
        let openclaw_subscription = agent == Some("openclaw")
            && identity.provider == "openai"
            && chatgpt_plan
            && native_responses
            && official_responses;
        let buffered_chat_subscription = hermes_subscription || iflow_subscription || qwen_subscription
            || named_tool_subscription || junie_subscription || vtcode_subscription;
        let upstream_streaming = streaming_requested || messages_subscription || buffered_chat_subscription;
        if chatgpt_plan || claude_codex_oauth || cursor_subscription || auggie_subscription {
            crate::routing_selection::validate_chatgpt_plan(
                &route,
                &required,
                upstream_streaming,
                claude_subscription,
                managed_messages_subscription,
            )
            .inspect_err(|status| {
                tracing::warn!(
                    status = status.as_u16(),
                    streaming = streaming_requested,
                    ?required,
                    "ChatGPT Responses route rejected"
                );
            })?;
        }
        if normalize_responses {
            prepare_chatgpt_plan(&mut input, true, identity).inspect_err(|status| {
                tracing::warn!(
                    status = status.as_u16(),
                    "ChatGPT Responses normalization failed"
                );
            })?;
        }
        if openclaw_subscription && model.capabilities.reasoning {
            // OpenClaw replays inline history. Request the opaque reasoning item
            // needed for subsequent tool results with storage disabled.
            let include = input
                .as_object_mut()
                .ok_or(StatusCode::BAD_REQUEST)?
                .entry("include")
                .or_insert_with(|| serde_json::json!([]))
                .as_array_mut()
                .ok_or(StatusCode::BAD_REQUEST)?;
            let encrypted_reasoning = serde_json::json!("reasoning.encrypted_content");
            if !include.contains(&encrypted_reasoning) {
                include.push(encrypted_reasoning);
            }
        }
        // The direct Messages bridge preserves text and tool ordering on the OpenAI
        // Responses API, including the reviewed Messages clients on the ChatGPT plan.
        let messages_responses = messages_request
            && matches!(&credential, CredentialSource::Bound(_))
            && (!chatgpt_plan || messages_subscription)
            && (official_responses || claude_codex_oauth);
        if claude_responses_effort.is_some() && !(claude_messages && messages_responses) {
            return Err(StatusCode::FORBIDDEN);
        }
        let mut search = model_protocol::hosted_search::Search::default();
        let thinking = (messages_request
            && !native
            && route.target == P::Chat
            && model.capabilities.reasoning)
            .then(|| {
                // Bind receipts to the actual deployment and current credential without retaining it.
                let mut auth = ring::digest::Context::new(&ring::digest::SHA256);
                for name in ["authorization", "api-key", "x-api-key", "x-goog-api-key"] {
                    if let Some(value) = headers.get(name) {
                        auth.update(value.as_bytes());
                    }
                }
                let credential = hex::encode(auth.finish());
                let deployment = serde_json::json!([
                    model.api.id,
                    model.api.url,
                    route.endpoint.url,
                    route.endpoint.deployment,
                    credential,
                    model.headers.iter().collect::<std::collections::BTreeMap<_, _>>(),
                    route.endpoint.authentication
                ])
                .to_string();
                model_protocol::messages_thinking::Context::new(
                    identity,
                    deployment,
                    self.references.clone(),
                )
            });
        let codex_chat =
            responses_request && !native_responses && identity.session.ends_with(":codex");
        let mut response_tools = model_protocol::responses::ChatTools::default();
        let mut body = if gemini_request {
            if native_gemini {
                model_protocol::gemini::native(&input, model)?
            } else {
                let converted = model_protocol::gemini::to_chat(&input)?;
                model_protocol::chat::prepare(
                    model,
                    &identity.model,
                    &serde_json::to_vec(&converted).map_err(|_| StatusCode::BAD_REQUEST)?,
                )?
            }
        } else if native_responses {
            let normalized = normalize_responses.then(|| input.to_string());
            let body = normalized.as_deref().map_or(body, str::as_bytes);
            let subscription = (chatgpt_plan && official_responses) || codex_quota.is_some();
            let stateless_openai =
                subscription && (responses_acp || agent == Some("codex") || openclaw_subscription);
            let prepare = if stateless_openai {
                model_protocol::responses::native_openai_stateless
            } else {
                model_protocol::responses::native
            };
            prepare(model, identity, body, &self.references).inspect_err(|status| {
                if let Some(subscription) = credential.responses_subscription() {
                    tracing::warn!(
                        subscription,
                        status = status.as_u16(),
                        "Subscription Responses request failed relay validation"
                    );
                }
            })?
        } else if responses_request {
            let mut input =
                serde_json::from_slice(body).map_err(|_| StatusCode::BAD_REQUEST)?;
            let effort = if codex_chat {
                model_protocol::responses::codex_chat_effort(&mut input)?
            } else {
                model_protocol::responses::chat_effort(&mut input, model)?
            };
            let (mut converted, tools) = model_protocol::responses::to_chat(&input, codex_chat)?;
            response_tools = tools;
            // Only the Codex Responses -> Chat bridge needs Moonshot's draft-07 form.
            // Gate on the resolved endpoint, including any deployment URL override.
            if codex_chat
                && route.target == P::Chat
                && model_protocol::moonshot_schema::upstream_requires_ref_sibling_all_of(
                    &route.endpoint.url,
                )
            {
                model_protocol::moonshot_schema::wrap_ref_siblings_in_chat_tools(
                    &mut converted,
                );
            }
            if route.target == P::Chat && (codex_chat || effort.is_some()) {
                model_protocol::responses::configure_codex_chat(&mut converted, model, effort.as_deref());
            }
            model_protocol::chat::prepare(
                model,
                &identity.model,
                &serde_json::to_vec(&converted).map_err(|_| StatusCode::BAD_REQUEST)?,
            )?
        } else if native {
            let mut body = model_protocol::messages::native(model, &identity.model, body)?;
            if official_deepseek_messages_url(&model.api).is_some() {
                model_protocol::messages::prepare_deepseek_native(&mut body)?;
            } else if official_alibaba_messages_url(&model.api).is_some() {
                model_protocol::messages::prepare_hosted_native(&mut body)?;
            }
            body
        } else if messages_responses {
            if input["model"].as_str() != Some(identity.model.as_str()) {
                return Err(StatusCode::FORBIDDEN);
            }
            if required.contains(&C::Tools) && !model.capabilities.toolcall {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
            let upstream_owns_sampling = messages_subscription
                || (claude_session && identity.provider == "openai" && !model.capabilities.temperature);
            if upstream_owns_sampling && input["temperature"].as_f64() == Some(1.0) {
                // The reviewed Messages clients can supply this default.
                input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?.remove("temperature");
            }
            (_, _, search) = model_protocol::hosted_search::request(&input)?;
            let mut converted = model_protocol::messages_responses_request::to_responses(&input)?;
            let exceeds_output_limit = model.limit.output > 0
                && converted["max_output_tokens"]
                    .as_u64()
                    .is_some_and(|count| count > model.limit.output);
            if exceeds_output_limit
                || converted.get("temperature").is_some() && !model.capabilities.temperature
                || converted.get("reasoning").is_some()
                    && !crate::routing_selection::allows_no_reasoning(model)
                || converted["input"].as_array().into_iter().flatten().any(|item| {
                    item["content"].as_array().into_iter().flatten().any(|part| {
                        !matches!(part["type"].as_str(), Some("input_text" | "output_text"))
                            && !(claude_messages && model.capabilities.input.image
                                && part["type"] == "input_image")
                    })
                })
            {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
            if messages_subscription {
                // The Messages SDK requires an output limit. Validate it against the
                // selected model above, then let the subscription endpoint set the limit.
                converted
                    .as_object_mut()
                    .ok_or(StatusCode::BAD_REQUEST)?
                    .remove("max_output_tokens");
                // The subscription expects SSE, including for clients requesting JSON.
                converted["stream"] = true.into();
            }
            converted["model"] = model.api.id.clone().into();
            converted
        } else if messages_request {
            let input =
                serde_json::from_slice(body).map_err(|_| StatusCode::BAD_REQUEST)?;
            let converted = match &thinking {
                Some(context) => context.request(&input)?,
                None => model_protocol::messages::to_chat(&input)?,
            };
            model_protocol::chat::prepare(
                model,
                &identity.model,
                &serde_json::to_vec(&converted).map_err(|_| StatusCode::BAD_REQUEST)?,
            )?
        } else if codebuddy_subscription || dirac_subscription || droid_subscription || goose_subscription
            || grok_subscription || hermes_subscription || iflow_subscription || kilocode_subscription || trae_subscription
            || named_tool_subscription || corust_subscription || harn_subscription || junie_subscription
            || omp_subscription || poolside_subscription || stakpak_subscription || vtcode_subscription
        {
            let chat = serde_json::to_vec(&input).map_err(|_| StatusCode::BAD_REQUEST)?;
            model_protocol::chat::prepare(model, &identity.model, &chat)?
        } else {
            model_protocol::chat::prepare(model, &identity.model, body)?
        };
        let streaming = streaming_requested;
        if messages_request && !native && route.target == P::Chat {
            model_protocol::messages_thinking::configure(&mut body, &input, model)?;
        }
        // This conversion carries text and tools, not replayable thinking. A missing
        // Gemini thinkingConfig must not enable a Chat deployment's default reasoning.
        // to_chat already rejects explicit thinking requests that cannot be preserved.
        if gemini_request && !native_gemini && route.target == P::Chat {
            model_protocol::messages_thinking::configure(
                &mut body,
                &serde_json::json!({"thinking":{"type":"disabled"}}),
                model,
            )?;
        }
        if route.conversion_required && route.target != P::Chat && !messages_responses {
            if (messages_request && input["thinking"]["type"] == "disabled")
                || (responses_request && input["reasoning"]["effort"] == "none")
                || (gemini_request && model_protocol::gemini::thinking_disabled(&input))
            {
                body["reasoning_effort"] = "none".into();
            }
            body["stream"] = upstream_streaming.into();
            if route.target == P::Messages
                && body.get("max_tokens").is_none()
                && body.get("max_completion_tokens").is_none()
            {
                if model.limit.output == 0 {
                    return Err(StatusCode::UNPROCESSABLE_ENTITY);
                }
                body["max_tokens"] = model.limit.output.into();
            }
            let thinking_level = if gemini_shadow.is_some() {
                body.as_object_mut()
                    .ok_or(StatusCode::BAD_REQUEST)?
                    .remove("reasoning_effort")
                    .map(|effort| model_protocol::gemini::chat_thinking_level(model, &effort))
                    .transpose()?
            } else {
                None
            };
            body = model_protocol::protocol_bridge::request(route.target, &body)?;
            if let Some(shadow) = &gemini_shadow {
                shadow.replay_chat(&mut body)?;
                if let Some(level) = thinking_level {
                    body["generationConfig"]["thinkingConfig"] =
                        serde_json::json!({"thinkingLevel": level});
                }
            }
        }
        if inline_chat_subscription || auggie_subscription {
            // Chat validation already checked the limit against the bound model.
            // Subscription Responses supplies its own generation limit.
            body.as_object_mut()
                .ok_or(StatusCode::BAD_REQUEST)?
                .remove("max_output_tokens");
        }
        if (chatgpt_plan || claude_codex_oauth || cursor_subscription || auggie_subscription)
            && route.conversion_required
        {
            prepare_chatgpt_plan(&mut body, false, identity)?;
        }
        if (gemini_subscription || openclaw_chat_subscription || codebuddy_subscription || droid_subscription
            || goose_subscription || hermes_subscription || iflow_subscription || kilocode_subscription
            || qoder_subscription || qwen_subscription || trae_subscription || named_tool_subscription
            || dimcode_subscription || dirac_subscription || glm_subscription || grok_subscription
            || managed_messages_subscription || native_chat_subscription)
            && model.capabilities.reasoning
        {
            body["include"] = serde_json::json!(["reasoning.encrypted_content"]);
        }
        let auggie_turn = if auggie_subscription {
            let connection = model.connection().ok_or(StatusCode::FORBIDDEN)?;
            let scope = ConnectionRelayIdentity {
                relay: identity.clone(),
                connection_id: connection.id.clone(),
                revision: connection.revision.clone(),
            };
            Some(crate::auggie_subscription::REPLAY.prepare(scope, &mut body)?)
        } else {
            None
        };
        // Apply the validated effort after the generic request conversion checks.
        if let Some(effort) = claude_responses_effort.or(managed_chat_effort.as_deref()) {
            if !model_protocol::responses::supports_effort(model, effort) {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
            body["reasoning"] = serde_json::json!({"effort": effort});
        }
        if vertex.is_some() && route.target == P::Messages {
            let body = body.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
            body.remove("model");
            body.insert("anthropic_version".into(), "vertex-2023-10-16".into());
        }
        if credential.is_snowflake() {
            let object = body.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
            if let Some(limit) = object.remove("max_tokens") {
                if object.insert("max_completion_tokens".into(), limit).is_some() {
                    return Err(StatusCode::BAD_REQUEST);
                }
            }
        }
        if let Some(effort) = kimi_effort {
            kimi_code::apply(&mut body, route.target, effort)?;
        }
        if codex_quota.is_some() {
            if identity.session.ends_with(":ordinary") {
                crate::codex_oauth_transport::prepare_sdk_input(&mut body);
            }
            body["store"] = false.into();
            // The official subscription Responses endpoint owns sampling and output limits.
            let object = body.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
            for unsupported in ["max_output_tokens", "temperature", "top_p"] {
                object.remove(unsupported);
            }
            if !identity.session.ends_with(":ordinary") && !object.contains_key("instructions") {
                body["instructions"] = "".into();
            }
        }
        let inline_chat_history = if inline_chat_subscription
            && matches!(&credential, CredentialSource::Bound(_))
        {
            let connection = model.connection().ok_or(StatusCode::FORBIDDEN)?;
            let binding = ConnectionRelayIdentity {
                relay: identity.clone(),
                connection_id: connection.id.clone(),
                revision: connection.revision.clone(),
            };
            Some(model_protocol::responses_history::InlineChatHistory::prepare(
                self.inline_chat_history.clone(),
                &binding,
                &mut body,
                droid_subscription,
            )?)
        } else {
            None
        };
        if credential.is_opencode() {
            let limits = match route.target {
                P::Chat => [body.get("max_tokens"), body.get("max_completion_tokens")],
                P::Responses => [body.get("max_output_tokens"), None],
                P::Messages => [body.get("max_tokens"), None],
                P::Gemini => [body.pointer("/generationConfig/maxOutputTokens"), None],
            };
            for limit in limits.into_iter().flatten() {
                let count = limit.as_u64().filter(|count| *count > 0).ok_or(StatusCode::BAD_REQUEST)?;
                if count > model.limit.output {
                    return Err(StatusCode::UNPROCESSABLE_ENTITY);
                }
            }
            #[cfg(feature = "test-support")]
            if credential.is_opencode_console() {
                use_loopback_opencode_console(&mut url);
            } else {
                use_loopback_opencode_go(&mut url);
            }
        }
        #[cfg(feature = "test-support")]
        if credential.is_xiaomi_token() {
            crate::xiaomi_token::use_loopback(&mut url);
        }
        #[cfg(feature = "test-support")]
        if credential.is_minimax_token() {
            use_loopback_minimax_token(&mut url);
        }
        #[cfg(feature = "test-support")]
        if matches!(&credential, CredentialSource::Bound(bound) if bound.is_azure_key()) {
            crate::credential::azure_key::use_loopback(&mut url);
        }
        let no_model_headers = std::collections::HashMap::new();
        let model_headers = match credential {
            CredentialSource::Legacy(_) => &model.headers,
            // Bound routes already carry their verified auth and outbound headers.
            CredentialSource::Bound(_) => &no_model_headers,
        };
        // The fixture only replaces execution after the official target and
        // bound credentials pass the same validation as a production request.
        #[cfg(feature = "test-support")]
        if matches!(&credential, CredentialSource::Bound(bound) if bound.azure_deployment().is_some())
            && let Ok(mut origin) = AZURE_ENTRA_FIXTURE_ORIGIN.try_with(Clone::clone)
        {
            origin.set_path(url.path());
            url = origin;
        }
        #[cfg(feature = "test-support")]
        if (chatgpt_plan || messages_responses || normalize_responses || cursor_subscription)
            && let Ok(mut origin) = RESPONSES_API_FIXTURE_ORIGIN.try_with(Clone::clone)
        {
            origin.set_path(url.path());
            url = origin;
        }
        #[cfg(feature = "test-support")]
        if credential.is_kimi_code()
            && let Ok(mut origin) = KIMI_CODE_FIXTURE_ORIGIN.try_with(Clone::clone)
        {
            origin.set_path(url.path());
            url = origin;
        }
        #[cfg(feature = "test-support")]
        if credential.is_alibaba_coding()
            && let Ok(mut origin) = ALIBABA_CODING_FIXTURE_ORIGIN.try_with(Clone::clone)
        {
            origin.set_path(url.path());
            url = origin;
        }
        #[cfg(feature = "test-support")]
        use_loopback_volcengine_coding(&mut url);
        #[cfg(feature = "test-support")]
        if credential.is_alibaba_token() {
            use_loopback_alibaba_token(&mut url);
        }
        #[cfg(feature = "test-support")]
        if credential.is_tencent_coding()
            && let Ok(mut origin) = TENCENT_CODING_FIXTURE_ORIGIN.try_with(Clone::clone)
        {
            origin.set_path(url.path());
            url = origin;
        }
        #[cfg(feature = "test-support")]
        if credential.is_tencent_token()
            && let Ok((base, address)) = TENCENT_TOKEN_FIXTURE.try_with(|target| *target)
            && url.as_str().strip_prefix(base) == Some("/chat/completions")
        {
            url = reqwest::Url::parse(&format!("http://{address}{}", url.path())).unwrap();
        }
        #[cfg(feature = "test-support")]
        use_loopback_scnet_token(&mut url);
        #[cfg(feature = "test-support")]
        use_loopback_stepfun(&mut url);
        #[cfg(feature = "test-support")]
        if url.as_str().strip_prefix(crate::credential::KUAE_CODING_BASE)
            == Some("/chat/completions")
            && let Ok(mut origin) = KUAE_CODING_FIXTURE_ORIGIN.try_with(Clone::clone)
        {
            origin.set_path(url.path());
            url = origin;
        }
        #[cfg(feature = "test-support")]
        if credential.is_bedrock_key() {
            use_loopback_bedrock_key(&mut url);
        }
        #[cfg(feature = "test-support")]
        if let Ok(address) = VERTEX_EXPRESS_FIXTURE.try_with(|address| *address) {
            assert_eq!(identity.provider, "google-vertex");
            assert!(
                url.as_str()
                    .strip_prefix(model_protocol::endpoint_urls::VERTEX_EXPRESS_GEMINI_BASE)
                    .is_some_and(|path| path.starts_with("/models/")),
                "unexpected Vertex Express fixture endpoint"
            );
            let mut origin = reqwest::Url::parse(&format!("http://{address}")).unwrap();
            origin.set_path(url.path());
            origin.set_query(url.query());
            url = origin;
        }
        #[cfg(feature = "test-support")]
        if vertex.is_some() {
            url = crate::vertex::fixture_url(url);
        }
        let mut response = crate::execution::send(
            &self.client, url, headers, &body, streaming, model_headers, &cancel, credential, identity,
        ).await?;
        if messages_responses && let Some(subscription) = credential.responses_subscription() {
            tracing::debug!(
                subscription,
                status = response.status().as_u16(),
                client_streaming = streaming,
                "Subscription Messages relay received Responses headers"
            );
        }
        if !response.status().is_success() {
            return crate::execution::reject(response, &cancel, &body, credential, responses_request)
                .await;
        }
        use reqwest::header::{CONTENT_TYPE, HeaderValue};
        if (chatgpt_plan || codex_quota.is_some()) && upstream_streaming
            && !response.headers().contains_key(CONTENT_TYPE)
        {
            // Both ChatGPT subscription routes request SSE. The decoder still
            // validates framing and completion when the upstream omits the header.
            response
                .headers_mut()
                .insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
        }
        if messages_responses {
            return crate::execution::messages_responses(
                response,
                identity.model.clone(),
                streaming,
                upstream_streaming,
                cancel,
                search,
            )
            .await;
        }
        let response = if let Some(turn) = auggie_turn {
            model_protocol::protocol_bridge_stream::auggie_subscription_response(
                response,
                identity.model.clone(),
                cancel.clone(),
                move |output| turn.complete(output),
            )
            .await?
        } else if buffered_chat_subscription && !streaming {
            model_protocol::protocol_bridge_stream::responses_json_from_stream(
                response, identity.model.clone(), cancel.clone(), inline_chat_history,
            ).await?
        } else if let Some(shadow) = gemini_shadow {
            model_protocol::protocol_bridge_stream::gemini_chat_response(
                response, identity.model.clone(), streaming, cancel.clone(), shadow,
            )
            .await?
        } else if route.conversion_required && route.target != P::Chat {
            model_protocol::protocol_bridge_stream::response_with_history(
                response,
                route.target,
                identity.model.clone(),
                streaming,
                cancel.clone(),
                inline_chat_history,
            )
            .await?
        } else {
            response
        };
        if gemini_request {
            return model_protocol::gemini_stream::response(
                response,
                identity.model.clone(),
                streaming,
                native_gemini,
                cancel,
            )
            .await;
        }
        if responses_request {
            return model_protocol::responses_stream::response(
                response,
                model_protocol::responses_stream::Output {
                    identity: identity.clone(),
                    native: native_responses,
                    codex_chat,
                    tool_names: response_tools,
                    streaming,
                    store: native_responses && body["store"] != false,
                    references: self.references.clone(),
                },
                cancel,
            )
            .await.inspect_err(|status| {
                if codex_quota.is_some() {
                    tracing::warn!(status = status.as_u16(), "Codex streaming response rejected after upstream success");
                }
            });
        }
        if messages_request {
            if let Some(context) = thinking {
                return model_protocol::messages_thinking::response(
                    response,
                    context,
                    &identity.model,
                    streaming,
                    cancel,
                )
                .await;
            }
            return model_protocol::messages_stream::response(
                response,
                identity.model.clone(),
                streaming,
                native,
                cancel,
            )
            .await;
        }
        crate::execution::chat_response(response, streaming, cancel)
    }
}

fn prepare_grok_subscription(input: &mut serde_json::Value, model: &str) -> Result<(), StatusCode> {
    let title_request = input.pointer("/tool_choice/function/name").and_then(serde_json::Value::as_str)
        == Some("session_title");
    let object = input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
    // The reviewed Grok client supplies this sampling default when generating a title.
    if title_request
        && let Some(temperature) = object.remove("temperature")
        && temperature.as_f64() != Some(1.0)
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let messages = object.get_mut("messages").and_then(serde_json::Value::as_array_mut)
        .ok_or(StatusCode::BAD_REQUEST)?;
    for message in messages {
        if message["role"] == "assistant"
            && let Some(model_id) = message.as_object_mut().and_then(|entry| entry.remove("model_id"))
            && model_id.as_str() != Some(model)
        {
            return Err(StatusCode::FORBIDDEN);
        }
    }
    Ok(())
}

fn prepare_trae_subscription(input: &mut serde_json::Value) -> Result<(), StatusCode> {
    let messages = input.get_mut("messages")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or(StatusCode::BAD_REQUEST)?;
    for message in messages {
        if message["role"] != "assistant" {
            continue;
        }
        let Some(calls) = message.get_mut("tool_calls").and_then(serde_json::Value::as_array_mut) else {
            continue;
        };
        for call in calls {
            // TRAE replays streaming chunk indices in complete Chat messages.
            // The Responses bridge correlates calls and results by their original IDs.
            let call = call.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
            if let Some(index) = call.remove("index")
                && index.as_u64().is_none()
            {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
        }
    }
    Ok(())
}

fn prepare_iflow_subscription(input: &mut serde_json::Value) -> Result<(), StatusCode> {
    let object = input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
    // iFlow supplies sampling defaults and an iFlow-specific limit. The
    // subscription owns sampling and output limits after Chat validation.
    for (field, max) in [("temperature", 2.0), ("top_p", 1.0)] {
        if let Some(value) = object.remove(field)
            && !value.as_f64().is_some_and(|value| (0.0..=max).contains(&value))
        {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }
    if let Some(limit) = object.remove("max_new_tokens") {
        if object.get("max_tokens").is_some_and(|value| value != &limit)
            || object.contains_key("max_completion_tokens")
        {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        object.insert("max_tokens".into(), limit);
    }
    Ok(())
}

fn prepare_poolside_subscription(input: &mut serde_json::Value) -> Result<(), StatusCode> {
    // Poolside adds ephemeral hints to Chat text parts and function definitions.
    // Responses manages prompt caching independently.
    let remove_cache_hint = |value: &mut serde_json::Value| {
        if let Some(hint) = value.as_object_mut().and_then(|object| object.remove("cache_control"))
            && hint != serde_json::json!({"type": "ephemeral"})
        {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        Ok(())
    };
    let messages = input.get_mut("messages")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or(StatusCode::BAD_REQUEST)?;
    for message in messages {
        if let Some(parts) = message.get_mut("content").and_then(serde_json::Value::as_array_mut) {
            for part in parts {
                if part["type"] == "text" {
                    remove_cache_hint(part)?;
                }
            }
        }
    }
    if let Some(tools) = input.get_mut("tools").and_then(serde_json::Value::as_array_mut) {
        for tool in tools {
            if tool["type"] == "function" {
                remove_cache_hint(tool)?;
            }
        }
    }
    Ok(())
}

fn prepare_vtcode_subscription(input: &mut serde_json::Value) -> Result<(), StatusCode> {
    if let Some(tools) = input.get_mut("tools") {
        for tool in tools.as_array_mut().ok_or(StatusCode::BAD_REQUEST)? {
            let tool = tool.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
            // VT Code sends the same definition both flat and nested.
            for field in ["name", "description", "parameters"] {
                if let Some(value) = tool.remove(field)
                    && tool.get("function").and_then(|function| function.get(field)) != Some(&value)
                {
                    return Err(StatusCode::UNPROCESSABLE_ENTITY);
                }
            }
        }
    }
    Ok(())
}

fn prepare_junie_subscription(input: &mut serde_json::Value) -> Result<(), StatusCode> {
    let object = input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
    // The reviewed Junie Chat profile supplies these fixed defaults, including a
    // legacy text delimiter. The Responses route carries structured tool calls.
    for (field, expected) in [
        ("user", serde_json::json!("primary")),
        ("seed", serde_json::json!(100000)),
        ("n", serde_json::json!(1)),
        ("stop", serde_json::json!(["</COMMAND>"])),
    ] {
        if let Some(value) = object.remove(field) && value != expected {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }
    Ok(())
}

fn prepare_named_tool_result_subscription(
    input: &mut serde_json::Value,
    assistant_name: Option<&str>,
) -> Result<(), StatusCode> {
    let object = input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
    // The pinned clients supply a sampling default. The subscription owns sampling.
    if let Some(temperature) = object.remove("temperature")
        && !temperature.as_f64().is_some_and(|value| (0.0..=2.0).contains(&value))
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    normalize_named_tool_results(input, assistant_name)
}

fn normalize_named_tool_results(
    input: &mut serde_json::Value,
    assistant_name: Option<&str>,
) -> Result<(), StatusCode> {
    // The pinned clients repeat the function name on Chat tool results. Responses identifies
    // each result by call ID, so confirm the redundant name before converting it.
    let messages = input.get_mut("messages")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or(StatusCode::BAD_REQUEST)?;
    let mut call_names = std::collections::HashMap::new();
    for message in messages {
        if message["role"] == "assistant" && let Some(calls) = message["tool_calls"].as_array() {
            call_names.extend(calls.iter().filter_map(|call| {
                Some((call["id"].as_str()?.to_owned(), call["function"]["name"].as_str()?.to_owned()))
            }));
        }
        // LangChain tags the reviewed DeepAgents assistant's own reply with its graph name.
        if message["role"] == "assistant"
            && let Some(name) = assistant_name
            && message["name"].as_str() == Some(name)
        {
            message.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?.remove("name");
        }
        if message["role"] == "tool"
            && let Some(name) = message.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?.remove("name")
        {
            let expected = message["tool_call_id"].as_str()
                .and_then(|id| call_names.get(id))
                .map(String::as_str);
            if name.as_str().is_none_or(|name| Some(name) != expected) {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
        }
    }
    Ok(())
}

fn prepare_codebuddy_subscription(input: &mut serde_json::Value) -> Result<(), StatusCode> {
    let object = input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
    // CodeBuddy's pinned Chat client sends sampling defaults and internal
    // request metadata. Subscription sampling and cache policy are server-owned.
    for (field, max) in [("temperature", 2.0), ("top_p", 1.0)] {
        if let Some(value) = object.remove(field)
            && !value.is_null()
            && !value.as_f64().is_some_and(|n| (0.0..=max).contains(&n))
        {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }
    object.remove("cache_retention");
    object.remove("extra_vars");
    // The auxiliary request uses this pair even for models that cannot
    // disable reasoning. Use the subscription model's default for that call.
    if object.get("reasoning_summary").and_then(serde_json::Value::as_str) == Some("auto")
        && object.get("reasoning_effort").and_then(serde_json::Value::as_str) == Some("none")
    {
        object.remove("reasoning_summary");
        object.remove("reasoning_effort");
    }
    let messages = object.get_mut("messages")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or(StatusCode::BAD_REQUEST)?;
    for message in messages {
        let message = message.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
        for field in [
            "agent",
            "conversationRequestId",
            "entryId",
            "messageId",
            "model",
            "queuePosition",
            "queueTotal",
            "requestModelId",
            "requestModelName",
            "startsNewUserRequest",
            "stepSeq",
            "traceId",
        ] {
            message.remove(field);
        }
        if message.get("role").and_then(serde_json::Value::as_str) == Some("assistant")
            && let Some(parts) = message.get_mut("content").and_then(serde_json::Value::as_array_mut)
        {
            // CodeBuddy wraps streamed Chat text with an empty Responses annotation list.
            for part in parts {
                if part["type"] == "text"
                    && part["annotations"].as_array().is_some_and(Vec::is_empty)
                    && let Some(part) = part.as_object_mut()
                {
                    part.remove("annotations");
                }
            }
        }
    }
    Ok(())
}

fn prepare_chatgpt_plan(
    input: &mut serde_json::Value,
    native: bool,
    identity: &RelayIdentity,
) -> Result<(), StatusCode> {
    use serde_json::{Value, json};
    const LEGACY_NAMESPACE: &str = "shiju";
    let object = input.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
    if ["conversation", "previous_response_id"]
        .iter()
        .any(|key| object.get(*key).is_some_and(|value| !value.is_null()))
        || object.get("background").is_some_and(|value| value != false && !value.is_null())
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    // Native Responses has a pre-existing provider-specific normalization.
    // A converted request's limits and sampling controls are part of its client contract.
    if native {
        for field in [
            "background",
            "conversation",
            "max_output_tokens",
            "max_tool_calls",
            "metadata",
            "moderation",
            "multi_agent",
            "previous_response_id",
            "prompt",
            "prompt_cache_retention",
            "safety_identifier",
            "temperature",
            "top_logprobs",
            "top_p",
            "truncation",
            "user",
        ] {
            object.remove(field);
        }
    } else if ["max_output_tokens", "temperature", "top_p", "reasoning"]
        .iter()
        .any(|field| object.contains_key(*field))
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let sdk_request = native && identity.session.ends_with(":ordinary");
    let mut tools = object.remove("tools");
    if let Some(tools) = &mut tools {
        for tool in tools.as_array_mut().ok_or(StatusCode::BAD_REQUEST)? {
            match tool["type"].as_str() {
                // The SDK defaults ordinary functions to strict mode, which rejects
                // schemas with constructs outside the Responses strict subset.
                Some("function") if sdk_request => tool["strict"] = false.into(),
                Some("function") => prepare_chatgpt_function(tool),
                Some("namespace") if native => {
                    if let Some(functions) = tool.get_mut("tools").and_then(Value::as_array_mut) {
                        for function in functions {
                            prepare_chatgpt_function(function);
                        }
                    }
                }
                Some("custom" | "web_search" | "web_search_preview") if native => {}
                _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
            }
        }
    }
    let replay_tools = tools.as_ref().and_then(Value::as_array).filter(|tools| {
        native
            && !tools
                .iter()
                .any(|tool| tool["type"] == "namespace" && tool["name"] == LEGACY_NAMESPACE)
    });
    let items = object.get_mut("input").ok_or(StatusCode::BAD_REQUEST)?;
    if let Some(text) = items.as_str() {
        *items = json!([{"role":"user","content":text}]);
    }
    for item in items.as_array_mut().ok_or(StatusCode::BAD_REQUEST)? {
        if item["type"] == "item_reference" {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        if item["role"] == "system" {
            item["role"] = "developer".into();
        }
        // Older turns recorded the namespace added by the relay to flat tools.
        if item["namespace"] == LEGACY_NAMESPACE
            && item["name"].is_string()
            && replay_tools.is_some_and(|tools| {
                tools.iter().any(|tool| {
                    tool["name"] == item["name"]
                        && matches!(
                            (item["type"].as_str(), tool["type"].as_str()),
                            (Some("function_call"), Some("function"))
                                | (Some("custom_tool_call"), Some("custom"))
                        )
                })
            })
            && let Some(item) = item.as_object_mut()
        {
            item.remove("namespace");
        }
    }
    object.insert("store".into(), false.into());
    if !native {
        object.entry("instructions").or_insert_with(|| "".into());
    }
    if let Some(tools) = tools {
        object.insert("tools".into(), tools);
    }
    Ok(())
}

fn prepare_chatgpt_function(tool: &mut serde_json::Value) {
    if tool["type"] == "function"
        && tool["strict"] == true
        && let Some(schema) = tool.get_mut("parameters")
    {
        model_protocol::responses::normalize_strict_function_schema(schema);
    }
}

fn validate_path(path: &str) -> Result<(), StatusCode> {
    match path {
        "/v1/chat/completions"
        | "/v1/messages"
        | "/v1/responses"
        | "/v1beta/generateContent"
        | "/v1beta/streamGenerateContent"
        | "/v1beta/models"
        | "/v1beta/model" => Ok(()),
        _ => Err(StatusCode::UNPROCESSABLE_ENTITY),
    }
}

#[cfg(test)]
#[path = "model_connections_relay_tests.rs"]
mod model_connections_relay_tests;
