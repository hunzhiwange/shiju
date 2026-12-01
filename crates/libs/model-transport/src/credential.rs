//! Credential precedence for an explicitly selected provider and current auth snapshot.
use axum::http::{HeaderMap, StatusCode, header};
use model_protocols::{ModelProtocol, ProtocolAuthentication, ProtocolEndpoint};

use crate::quota_gate::Account;

#[cfg(test)]
#[path = "bedrock_key_tests.rs"]
mod bedrock_key_tests;

pub mod azure_key;
#[cfg(test)]
#[path = "credential/azure_key_tests.rs"]
mod azure_key_tests;

pub const KUAE_CODING_BASE: &str = "https://coding-plan-endpoint.kuaecloud.net/v1";

pub const TENCENT_TOKEN_CHINA_BASE: &str = "https://tokenhub.tencentmaas.com/plan/v3";
pub const TENCENT_TOKEN_INTL_BASE: &str = "https://tokenhub-intl.tencentcloudmaas.com/plan/v3";

pub fn valid_tencent_token_key(key: &str) -> bool {
    key.strip_prefix("sk-tp-").is_some_and(|suffix| !suffix.is_empty())
        && key.bytes().all(|byte| byte.is_ascii_graphic())
}

pub const VOLCENGINE_CODING_BASE: &str = "https://ark.cn-beijing.volces.com/api/coding/v3";

pub const SCNET_TOKEN_BASE: &str = "https://api.scnet.cn/api/llm/v1";

pub fn is_scnet_token_key(key: &str) -> bool {
    key.strip_prefix("sk-tp-").is_some_and(|suffix| !suffix.is_empty())
        && key.bytes().all(|byte| byte.is_ascii_graphic())
}

pub fn is_opencode_console_key(key: &str) -> bool {
    key.strip_prefix("oc_sk_").is_some_and(|suffix| {
        !suffix.is_empty()
            && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
    })
}

/// A credential resolved by the gateway for the already bound connection.
pub struct BoundCredential(BoundAuth);

enum BoundAuth {
    ApiKey(String),
    DigitalOceanOAuth { key: String, base: String, operation: reqwest::Url },
    BedrockKey { key: String, base: String },
    Snowflake {
        key: String,
        base: String,
        operation: reqwest::Url,
        oauth: bool,
    },
    StepFunPlan { key: String, base: String, operation: reqwest::Url },
    AzureKey { target: azure_key::AzureKeyTarget, key: String },
    TencentToken { key: String, base: &'static str },
    StepFunPlan { key: String, base: String, operation: reqwest::Url },
    KuaeCoding(String),
    ScnetToken(String),
    TencentCoding(String),
    AlibabaToken { key: String, base: &'static str },
    AlibabaCoding { key: String, base: &'static str },
    KimiCode { key: String, base: &'static str, user_agent: header::HeaderValue },
    VolcengineCoding(String),
    MiniMaxToken { key: String, base: &'static str },
    XiaomiToken { key: String, base: &'static str },
    OpenCode {
        key: String,
        session: header::HeaderValue,
        console_user_agent: Option<header::HeaderValue>,
    },
    ChatGpt(HeaderMap),
    VertexAdc { target: crate::vertex::Target, bearer: header::HeaderValue },
    Copilot { base: reqwest::Url, headers: HeaderMap },
    AzureEntra {
        url: reqwest::Url,
        protocol: ModelProtocol,
        deployment: String,
        headers: HeaderMap,
    },
    Managed {
        url: reqwest::Url,
        protocol: ModelProtocol,
        headers: HeaderMap,
        codex_quota: Option<Account>,
    },
}

impl BoundCredential {
    /// Bind the grant to the inference operation selected by the DigitalOcean adapter.
    pub fn digitalocean_oauth(key: String, api: &model_types::ApiInfo) -> Result<Self, StatusCode> {
        validate_key(&key)?;
        let operation = model_protocol::endpoint_urls::chat_url(api)?;
        Ok(Self(BoundAuth::DigitalOceanOAuth { key, base: api.url.clone(), operation }))
    }

    pub fn api_key(key: String) -> Result<Self, StatusCode> {
        validate_key(&key)?;
        Ok(Self(BoundAuth::ApiKey(key)))
    }

    pub fn azure_key(
        target: azure_key::AzureKeyTarget,
        key: String,
    ) -> Result<Self, StatusCode> {
        validate_key(&key)?;
        Ok(Self(BoundAuth::AzureKey { target, key }))
    }

    #[cfg(feature = "test-support")]
    pub(super) fn is_azure_key(&self) -> bool {
        matches!(&self.0, BoundAuth::AzureKey { .. })
    }

    /// Bind the Snowflake grant to the selected account's Cortex Chat operation.
    pub fn snowflake_oauth(key: String, api: &model_types::ApiInfo) -> Result<Self, StatusCode> {
        Self::snowflake(key, api, true)
    }

    pub fn snowflake_bearer(key: String, api: &model_types::ApiInfo) -> Result<Self, StatusCode> {
        Self::snowflake(key, api, false)
    }

    fn snowflake(key: String, api: &model_types::ApiInfo, oauth: bool) -> Result<Self, StatusCode> {
        validate_key(&key)?;
        let operation = model_protocol::endpoint_urls::chat_url(api)?;
        Ok(Self(BoundAuth::Snowflake { key, base: api.url.clone(), operation, oauth }))
    }

    /// The gateway supplies the official regional base validated for this connection.
    pub fn bedrock_key(key: String, base: String) -> Result<Self, StatusCode> {
        validate_key(&key)?;
        if !key.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        Ok(Self(BoundAuth::BedrockKey { key, base }))
    }

    pub fn stepfun_plan(key: String, api: &model_types::ApiInfo) -> Result<Self, StatusCode> {
        validate_key(&key)?;
        let operation = model_protocol::endpoint_urls::chat_url(api)?;
        Ok(Self(BoundAuth::StepFunPlan { key, base: api.url.clone(), operation }))
    }

    pub fn kuae_coding(key: String) -> Result<Self, StatusCode> {
        validate_key(&key)?;
        Ok(Self(BoundAuth::KuaeCoding(key)))
    }

    /// Bind an Alibaba Token Plan key to the selected region's Chat operation.
    pub fn alibaba_token(key: String, base: &'static str) -> Result<Self, StatusCode> {
        validate_key(&key)?;
        if !matches!(
            base,
            "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1"
                | "https://token-plan.cn-beijing.maas.aliyuncs.com/compatible-mode/v1"
        ) {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(Self(BoundAuth::AlibabaToken { key, base }))
    }

    pub fn scnet_token(key: String) -> Result<Self, StatusCode> {
        if !is_scnet_token_key(&key) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        Ok(Self(BoundAuth::ScnetToken(key)))
    }

    pub fn volcengine_coding(key: String) -> Result<Self, StatusCode> {
        validate_key(&key)?;
        Ok(Self(BoundAuth::VolcengineCoding(key)))
    }

    /// Bind the already selected regional Coding Plan key to its Chat operation.
    pub fn alibaba_coding(key: String, base: &'static str) -> Result<Self, StatusCode> {
        if !key.strip_prefix("sk-sp-").is_some_and(|suffix| !suffix.is_empty())
            || !key.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err(StatusCode::UNAUTHORIZED);
        }
        if !matches!(
            base,
            "https://coding.dashscope.aliyuncs.com/v1" | "https://coding-intl.dashscope.aliyuncs.com/v1"
        ) {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(Self(BoundAuth::AlibabaCoding { key, base }))
    }

    pub fn tencent_coding(key: String) -> Result<Self, StatusCode> {
        if !crate::tencent_coding::valid_key(&key) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        Ok(Self(BoundAuth::TencentCoding(key)))
    }

    pub fn tencent_token(key: String, base: &'static str) -> Result<Self, StatusCode> {
        if !valid_tencent_token_key(&key) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        if !matches!(base, TENCENT_TOKEN_CHINA_BASE | TENCENT_TOKEN_INTL_BASE) {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(Self(BoundAuth::TencentToken { key, base }))
    }

    pub fn opencode_go(key: String, session: &str) -> Result<Self, StatusCode> {
        validate_key(&key)?;
        let session = header::HeaderValue::from_str(session).map_err(|_| StatusCode::BAD_REQUEST)?;
        Ok(Self(BoundAuth::OpenCode { key, session, console_user_agent: None }))
    }

    pub fn opencode_console(key: String, session: &str, user_agent: &str) -> Result<Self, StatusCode> {
        if !is_opencode_console_key(&key) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        let session = session.parse().map_err(|_| StatusCode::BAD_REQUEST)?;
        let user_agent = user_agent.parse().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        Ok(Self(BoundAuth::OpenCode { key, session, console_user_agent: Some(user_agent) }))
    }

    pub fn kimi_code(
        key: String,
        base: &'static str,
        user_agent: &str,
    ) -> Result<Self, StatusCode> {
        if !matches!(base, "https://api.kimi.com/coding/v1" | "https://api.kimi.ai/coding/v1") {
            return Err(StatusCode::FORBIDDEN);
        }
        validate_key(&key)?;
        if !key.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        let user_agent = user_agent.parse().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        Ok(Self(BoundAuth::KimiCode { key, base, user_agent }))
    }

    pub fn minimax_token(key: String, base: &'static str) -> Result<Self, StatusCode> {
        if !key.strip_prefix("sk-cp-").is_some_and(|suffix| !suffix.is_empty())
            || !key.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err(StatusCode::UNAUTHORIZED);
        }
        if !matches!(base, "https://api.minimax.io/anthropic/v1" | "https://api.minimax.cn/anthropic/v1") {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(Self(BoundAuth::MiniMaxToken { key, base }))
    }

    pub fn xiaomi_token(key: String, provider: &str) -> Result<Self, StatusCode> {
        let region = crate::xiaomi_token::region(provider).ok_or(StatusCode::FORBIDDEN)?;
        if !crate::xiaomi_token::accepts_key(provider, &key) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        Ok(Self(BoundAuth::XiaomiToken { key, base: region.base }))
    }

    pub fn is_kimi_code(&self) -> bool {
        matches!(self.0, BoundAuth::KimiCode { .. })
    }

    pub fn vertex_adc(target: crate::vertex::Target, bearer: header::HeaderValue) -> Self {
        Self(BoundAuth::VertexAdc { target, bearer })
    }

    pub(super) fn vertex_target(&self) -> Option<&crate::vertex::Target> {
        match &self.0 {
            BoundAuth::VertexAdc { target, .. } => Some(target),
            _ => None,
        }
    }

    pub fn chatgpt(token: &str) -> Result<Self, StatusCode> {
        let mut value = header::HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| StatusCode::UNAUTHORIZED)?;
        if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        value.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(header::AUTHORIZATION, value);
        Ok(Self(BoundAuth::ChatGpt(headers)))
    }

    pub fn azure_entra(
        url: reqwest::Url,
        protocol: ModelProtocol,
        deployment: &str,
        token: &str,
    ) -> Result<Self, StatusCode> {
        use model_protocol::generation::GenerationTransport;

        let host = url.host_str().ok_or(StatusCode::FORBIDDEN)?;
        let (domain, path) = match protocol {
            ModelProtocol::Messages => (".services.ai.azure.com", "/anthropic/v1/messages"),
            ModelProtocol::Chat => (".openai.azure.com", "/openai/v1/chat/completions"),
            ModelProtocol::Responses => (".openai.azure.com", "/openai/v1/responses"),
            ModelProtocol::Gemini => return Err(StatusCode::FORBIDDEN),
        };
        let resource = host.strip_suffix(domain).or_else(|| {
            (protocol != ModelProtocol::Messages)
                .then(|| host.strip_suffix(".services.ai.azure.com"))
                .flatten()
        });
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || url.path() != path
            || !resource.is_some_and(|name| !name.is_empty() && !name.contains('.'))
        {
            return Err(StatusCode::FORBIDDEN);
        }
        if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        let headers = protocol.headers(token, true).ok_or(StatusCode::UNAUTHORIZED)?;
        Ok(Self(BoundAuth::AzureEntra {
            url, protocol, deployment: deployment.into(), headers,
        }))
    }

    pub(super) fn azure_deployment(&self) -> Option<&str> {
        match &self.0 {
            BoundAuth::AzureEntra { deployment, .. } => Some(deployment),
            _ => None,
        }
    }

    pub fn codex(
        url: reqwest::Url,
        headers: HeaderMap,
        quota: Account,
    ) -> Result<Self, StatusCode> {
        crate::codex_oauth_transport::validate_url(&url)?;
        Ok(Self(BoundAuth::Managed {
            url,
            protocol: ModelProtocol::Responses,
            headers,
            codex_quota: Some(quota),
        }))
    }

    /// The gateway supplies a base URL vetted against the account's GitHub authority.
    pub fn copilot(base: reqwest::Url, headers: HeaderMap) -> Result<Self, StatusCode> {
        if base.scheme() != "https"
            || base.host_str().is_none()
            || !base.username().is_empty()
            || base.password().is_some()
            || base.path() != "/"
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return Err(StatusCode::FORBIDDEN);
        }
        if !headers.contains_key(header::AUTHORIZATION) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        Ok(Self(BoundAuth::Copilot { base, headers }))
    }

    pub(super) fn headers(
        &self,
        endpoint: &ProtocolEndpoint,
        url: &reqwest::Url,
    ) -> Result<HeaderMap, StatusCode> {
        match &self.0 {
            BoundAuth::ApiKey(key)
                if matches!(
                    endpoint.authentication,
                    ProtocolAuthentication::Bearer {} | ProtocolAuthentication::ApiKeyHeader { .. }
                ) =>
            {
                model_protocol::generation::endpoint_headers(endpoint, key)
            }
            BoundAuth::ApiKey(_) => Err(StatusCode::UNPROCESSABLE_ENTITY),
            BoundAuth::DigitalOceanOAuth { key, base, operation }
            | BoundAuth::StepFunPlan { key, base, operation } => {
                if endpoint.protocol != ModelProtocol::Chat
                    || endpoint.authentication != (ProtocolAuthentication::Bearer {})
                    || endpoint.deployment != *base
                    || url != operation
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                model_protocol::generation::endpoint_headers(endpoint, key)
            }
            BoundAuth::AzureKey { target, key } => {
                let model_protocols::ProtocolModelScope::Models { ids } = &endpoint.models else {
                    return Err(StatusCode::FORBIDDEN);
                };
                let [deployment] = ids.as_slice() else {
                    return Err(StatusCode::FORBIDDEN);
                };
                if endpoint.deployment != target.as_str()
                    || endpoint.authentication
                        != azure_key::AzureKeyTarget::authentication(endpoint.protocol)
                    || !target
                        .operation(endpoint.protocol, deployment)
                        .is_some_and(|expected| &expected == url)
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                model_protocol::generation::endpoint_headers(endpoint, key)
            }
            BoundAuth::Snowflake { key, base, operation, oauth } => {
                if endpoint.protocol != ModelProtocol::Chat
                    || endpoint.authentication != (ProtocolAuthentication::Bearer {})
                    || endpoint.deployment != *base
                    || url != operation
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                let mut headers = model_protocol::generation::endpoint_headers(endpoint, key)?;
                if *oauth {
                    headers.insert(
                        "x-snowflake-authorization-token-type",
                        header::HeaderValue::from_static("OAUTH"),
                    );
                }
                Ok(headers)
            }
            BoundAuth::BedrockKey { key, base } => {
                if endpoint.protocol != ModelProtocol::Chat
                    || endpoint.authentication != (ProtocolAuthentication::Bearer {})
                    || endpoint.deployment != *base
                    || url.as_str().strip_prefix(base.as_str()) != Some("/chat/completions")
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                model_protocol::generation::endpoint_headers(endpoint, key)
            }
            BoundAuth::KuaeCoding(key) => {
                if endpoint.protocol != ModelProtocol::Chat
                    || endpoint.authentication != (ProtocolAuthentication::Bearer {})
                    || endpoint.deployment != KUAE_CODING_BASE
                    || url.as_str().strip_prefix(KUAE_CODING_BASE) != Some("/chat/completions")
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                model_protocol::generation::endpoint_headers(endpoint, key)
            }
            BoundAuth::ScnetToken(key) => {
                if endpoint.protocol != ModelProtocol::Chat
                    || endpoint.authentication != (ProtocolAuthentication::Bearer {})
                    || endpoint.deployment != SCNET_TOKEN_BASE
                    || url.as_str().strip_prefix(SCNET_TOKEN_BASE) != Some("/chat/completions")
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                model_protocol::generation::endpoint_headers(endpoint, key)
            }
            BoundAuth::TencentToken { key, base } | BoundAuth::AlibabaToken { key, base } => {
                if endpoint.protocol != ModelProtocol::Chat
                    || !matches!(endpoint.authentication, ProtocolAuthentication::Bearer {})
                    || endpoint.deployment != *base
                    || url.as_str() != format!("{base}/chat/completions")
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                model_protocol::generation::endpoint_headers(endpoint, key)
            }
            BoundAuth::AlibabaCoding { key, base } => {
                if endpoint.protocol != ModelProtocol::Chat
                    || !matches!(endpoint.authentication, ProtocolAuthentication::Bearer {})
                    || url.as_str() != format!("{base}/chat/completions")
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                model_protocol::generation::endpoint_headers(endpoint, key)
            }
            BoundAuth::VolcengineCoding(key) => {
                if endpoint.protocol != ModelProtocol::Chat
                    || endpoint.deployment != VOLCENGINE_CODING_BASE
                    || !matches!(endpoint.authentication, ProtocolAuthentication::Bearer {})
                    || url.as_str().strip_prefix(VOLCENGINE_CODING_BASE)
                        != Some("/chat/completions")
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                model_protocol::generation::endpoint_headers(endpoint, key)
            }
            BoundAuth::XiaomiToken { key, base } => {
                if endpoint.protocol != ModelProtocol::Chat
                    || endpoint.deployment != *base
                    || url.as_str() != format!("{base}/chat/completions")
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                let mut endpoint = endpoint.clone();
                endpoint.authentication = ProtocolAuthentication::ApiKeyHeader { name: "api-key".into() };
                model_protocol::generation::endpoint_headers(&endpoint, key)
            }
            BoundAuth::MiniMaxToken { key, base } => {
                if endpoint.protocol != ModelProtocol::Messages
                    || !matches!(&endpoint.authentication, ProtocolAuthentication::ApiKeyHeader { name } if name == "x-api-key")
                    || endpoint.deployment != *base
                    || url.as_str() != format!("{base}/messages")
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                model_protocol::generation::endpoint_headers(endpoint, key)
            }
            BoundAuth::TencentCoding(key) => {
                let base = crate::tencent_coding::BASE;
                if endpoint.protocol != ModelProtocol::Chat
                    || !matches!(endpoint.authentication, ProtocolAuthentication::Bearer {})
                    || endpoint.deployment != base
                    || url.as_str() != format!("{base}/chat/completions")
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                model_protocol::generation::endpoint_headers(endpoint, key)
            }
            BoundAuth::OpenCode { key, session, console_user_agent } => {
                let prefix = if console_user_agent.is_some() { "/inference/" } else { "/inference/go/" };
                if !opencode_target(endpoint, url, prefix) {
                    return Err(StatusCode::FORBIDDEN);
                }
                // Console documents bearer authentication for each inference API.
                let mut endpoint = endpoint.clone();
                endpoint.authentication = ProtocolAuthentication::Bearer {};
                let mut headers = model_protocol::generation::endpoint_headers(&endpoint, key)?;
                headers.insert("x-opencode-session", session.clone());
                if let Some(user_agent) = console_user_agent {
                    headers.insert(header::USER_AGENT, user_agent.clone());
                    headers.insert("x-opencode-client", header::HeaderValue::from_static("shiju"));
                }
                Ok(headers)
            }
            BoundAuth::KimiCode { key, base, user_agent } => {
                let suffix = match (endpoint.protocol, &endpoint.authentication) {
                    (ModelProtocol::Chat, ProtocolAuthentication::Bearer {}) => "/chat/completions",
                    (ModelProtocol::Responses, ProtocolAuthentication::Bearer {}) => "/responses",
                    (ModelProtocol::Messages, ProtocolAuthentication::ApiKeyHeader { name })
                        if name == "x-api-key" => "/messages",
                    _ => return Err(StatusCode::FORBIDDEN),
                };
                if endpoint.deployment != *base || url.as_str() != format!("{base}{suffix}") {
                    return Err(StatusCode::FORBIDDEN);
                }
                let mut headers = model_protocol::generation::endpoint_headers(endpoint, key)?;
                headers.insert(header::USER_AGENT, user_agent.clone());
                Ok(headers)
            }
            BoundAuth::VertexAdc { target, bearer } => target.authorize(endpoint, url, bearer),
            BoundAuth::ChatGpt(headers) => {
                if url.as_str() == "https://api.openai.com/v1/responses"
                    && endpoint.protocol == ModelProtocol::Responses
                    && matches!(endpoint.authentication, ProtocolAuthentication::Bearer {} | ProtocolAuthentication::OAuthBearer {})
                {
                    Ok(headers.clone())
                } else {
                    Err(StatusCode::FORBIDDEN)
                }
            }
            BoundAuth::Copilot { base, headers } => {
                let path = match endpoint.protocol {
                    ModelProtocol::Chat => "/chat/completions",
                    ModelProtocol::Messages => "/v1/messages",
                    ModelProtocol::Responses => "/responses",
                    ModelProtocol::Gemini => return Err(StatusCode::FORBIDDEN),
                };
                if !matches!(endpoint.authentication, ProtocolAuthentication::OAuthBearer {})
                    || !base.join(path).is_ok_and(|target| &target == url)
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                let mut headers = headers.clone();
                if endpoint.protocol == ModelProtocol::Messages {
                    headers.insert("anthropic-version", header::HeaderValue::from_static("2023-06-01"));
                }
                Ok(headers)
            }
            BoundAuth::AzureEntra { url: target, protocol, deployment, headers } => {
                if target != url
                    || *protocol != endpoint.protocol
                    || !matches!(endpoint.authentication, ProtocolAuthentication::OAuthBearer {})
                    || !endpoint.models.contains(deployment)
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                Ok(headers.clone())
            }
            BoundAuth::Managed { url: target, protocol, headers, .. } => {
                if target != url
                    || *protocol != endpoint.protocol
                    || !matches!(
                        endpoint.authentication,
                        ProtocolAuthentication::Bearer {} | ProtocolAuthentication::OAuthBearer {}
                    )
                {
                    return Err(StatusCode::FORBIDDEN);
                }
                if !headers.contains_key(header::AUTHORIZATION) {
                    return Err(StatusCode::UNAUTHORIZED);
                }
                Ok(headers.clone())
            }
        }
    }

    pub(super) fn codex_quota(&self) -> Option<&Account> {
        match &self.0 {
            BoundAuth::Managed { codex_quota, .. } => codex_quota.as_ref(),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(super) fn fixture_subscription(url: reqwest::Url, headers: HeaderMap) -> Self {
        Self(BoundAuth::Managed { url, protocol: ModelProtocol::Chat, headers, codex_quota: None })
    }
}

#[cfg(test)]
#[path = "alibaba_token_credential_tests.rs"]
mod alibaba_token_credential_tests;

fn validate_key(key: &str) -> Result<(), StatusCode> {
    if key.trim().is_empty() || key.trim() == auth_types::OAUTH_DUMMY_KEY {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(())
}

fn opencode_target(endpoint: &ProtocolEndpoint, url: &reqwest::Url, prefix: &str) -> bool {
    if url.scheme() != "https"
        || url.host_str() != Some("opencode.ai")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return false;
    }
    let Some(path) = url.path().strip_prefix(prefix) else {
        return false;
    };
    match (endpoint.protocol, &endpoint.authentication) {
        (ModelProtocol::Chat, ProtocolAuthentication::Bearer {}) => {
            path == "openai/v1/chat/completions" && url.query().is_none()
        }
        (ModelProtocol::Responses, ProtocolAuthentication::Bearer {}) => {
            path == "openai/v1/responses" && url.query().is_none()
        }
        (ModelProtocol::Messages, ProtocolAuthentication::ApiKeyHeader { name })
            if name == "x-api-key" =>
        {
            path == "anthropic/v1/messages" && url.query().is_none()
        }
        (ModelProtocol::Gemini, ProtocolAuthentication::ApiKeyHeader { name })
            if name == "x-goog-api-key" =>
        {
            let Some(operation) = path.strip_prefix("google/v1beta/models/") else {
                return false;
            };
            let Some((model, method)) = operation.split_once(':') else {
                return false;
            };
            !model.is_empty()
                && model.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
                && matches!((method, url.query()),
                    ("generateContent", None) | ("streamGenerateContent", Some("alt=sse")))
        }
        _ => false,
    }
}

#[derive(Clone, Copy)]
pub(super) enum CredentialSource<'a> {
    Legacy(&'a model_types::Info),
    Bound(&'a BoundCredential),
}

impl CredentialSource<'_> {
    #[cfg(feature = "test-support")]
    pub(super) fn is_bedrock_key(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::BedrockKey { .. })))
    }

    pub fn headers(
        &self,
        endpoint: &ProtocolEndpoint,
        url: &reqwest::Url,
    ) -> Result<HeaderMap, StatusCode> {
        match self {
            Self::Legacy(info) => {
                let key = if matches!(endpoint.authentication, ProtocolAuthentication::None {}) {
                    String::new()
                } else {
                    credential(info, agent_auth::get(&info.id))?
                };
                model_protocol::generation::endpoint_headers(endpoint, &key)
            }
            Self::Bound(credential) => credential.headers(endpoint, url),
        }
    }

    #[cfg(feature = "test-support")]
    pub(super) fn is_alibaba_coding(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::AlibabaCoding { .. })))
    }

    pub(super) fn is_snowflake(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::Snowflake { .. })))
    }

    pub fn is_copilot(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::Copilot { .. })))
    }

    pub(super) fn is_tencent_coding(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::TencentCoding(_))))
    }

    pub(super) fn is_tencent_token(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::TencentToken { .. })))
    }

    pub(super) fn is_opencode(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::OpenCode { .. })))
    }

    #[cfg(feature = "test-support")]
    pub(super) fn is_opencode_console(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::OpenCode {
            console_user_agent: Some(_), ..
        })))
    }

    #[cfg(feature = "test-support")]
    pub(super) fn is_minimax_token(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::MiniMaxToken { .. })))
    }

    pub fn is_kimi_code(&self) -> bool {
        matches!(self, Self::Bound(credential) if credential.is_kimi_code())
    }

    #[cfg(feature = "test-support")]
    pub(super) fn is_xiaomi_token(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::XiaomiToken { .. })))
    }

    #[cfg(feature = "test-support")]
    pub(super) fn is_minimax_token(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::MiniMaxToken { .. })))
    }

    pub fn is_chatgpt_plan(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::ChatGpt(_))))
    }

    #[cfg(feature = "test-support")]
    pub(super) fn is_alibaba_token(&self) -> bool {
        matches!(self, Self::Bound(BoundCredential(BoundAuth::AlibabaToken { .. })))
    }

    pub fn codex_quota(&self) -> Option<&Account> {
        match self {
            Self::Legacy(_) => None,
            Self::Bound(credential) => credential.codex_quota(),
        }
    }
}

pub fn credential(
    info: &model_types::Info,
    current_auth: Option<auth_types::Info>,
) -> Result<String, StatusCode> {
    let real_key = |key: &str| {
        let key = key.trim();
        !key.is_empty()
            && key != auth_types::OAUTH_DUMMY_KEY
            && !(info.id == "xiaomi" && model_types::has_xiaomi_token_plan_prefix(key))
            && !(matches!(info.id.as_str(), "alibaba" | "alibaba-cn") && key.starts_with("sk-sp-"))
    };
    if let Some(key) = info.key.as_deref().filter(|v| {
        real_key(v)
            && matches!(
                info.source,
                model_types::ProviderSource::Config | model_types::ProviderSource::Custom
            )
    }) {
        return Ok(key.trim().into());
    }
    for name in &info.env {
        if let Some(key) = agent_env::get(name).filter(|v| real_key(v)) {
            return Ok(key.trim().into());
        }
    }
    match current_auth {
        Some(auth_types::Info::Api(api)) if real_key(&api.key) => Ok(api.key.trim().into()),
        Some(auth_types::Info::Oauth(oauth))
            if real_key(&oauth.access) && oauth.expires > chrono::Utc::now().timestamp_millis() =>
        {
            Ok(oauth.access)
        }
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

#[cfg(test)]
#[path = "scnet_token_credential_tests.rs"]
mod scnet_token_credential_tests;

#[cfg(test)]
#[path = "volcengine_coding_credential_tests.rs"]
mod volcengine_coding_credential_tests;
