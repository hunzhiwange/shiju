pub mod session_llm;
pub mod traits {
    pub use model_types::{
        ChatMessage, ChatRequest, ChatResponse, ConversationMessage, Provider, ProviderBounds,
        ProviderCapabilities, ProviderCapabilityError, StreamChunk, StreamError, StreamOptions,
        StreamResult, TokenUsage, ToolCall, ToolCallKind, ToolResultMessage, ToolsPayload,
        build_tool_instructions_text,
    };
}

#[allow(unused_imports)]
pub use traits::{
    ChatMessage, ChatRequest, ChatResponse, ConversationMessage, Provider, ProviderCapabilityError,
    ToolCall, ToolCallKind, ToolResultMessage,
};

use std::path::PathBuf;

const MAX_API_ERROR_CHARS: usize = 4096;

pub use config_provider::CompatibleApiMode;

#[derive(Debug, Clone)]
pub struct ProviderRuntimeOptions {
    pub configured_provider_ids: Vec<String>,

    pub auth_profile_override: Option<String>,

    pub provider_api_url: Option<String>,

    pub vibewindow_dir: Option<PathBuf>,

    pub secrets_encrypt: bool,

    pub reasoning_level: Option<String>,

    pub custom_provider_api_mode: Option<CompatibleApiMode>,

    pub max_tokens_override: Option<u32>,

    pub model_support_vision: Option<bool>,
}

impl Default for ProviderRuntimeOptions {
    fn default() -> Self {
        Self {
            configured_provider_ids: Vec::new(),
            auth_profile_override: None,
            provider_api_url: None,
            vibewindow_dir: None,
            secrets_encrypt: true,
            reasoning_level: None,
            custom_provider_api_mode: None,
            max_tokens_override: None,
            model_support_vision: None,
        }
    }
}

fn is_secret_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')
}

fn token_end(input: &str, from: usize) -> usize {
    let mut end = from;
    for (i, c) in input[from..].char_indices() {
        if is_secret_char(c) {
            end = from + i + c.len_utf8();
        } else {
            break;
        }
    }
    end
}

pub fn scrub_secret_patterns(input: &str) -> String {
    const PREFIXES: [(&str, usize); 26] = [
        ("sk-", 1),
        ("xoxb-", 1),
        ("xoxp-", 1),
        ("ghp_", 1),
        ("gho_", 1),
        ("ghu_", 1),
        ("github_pat_", 1),
        ("AIza", 1),
        ("AKIA", 1),
        ("\"access_token\":\"", 8),
        ("\"refresh_token\":\"", 8),
        ("\"id_token\":\"", 8),
        ("\"token\":\"", 8),
        ("\"api_key\":\"", 8),
        ("\"client_secret\":\"", 8),
        ("\"app_secret\":\"", 8),
        ("\"verify_token\":\"", 8),
        ("access_token=", 8),
        ("refresh_token=", 8),
        ("id_token=", 8),
        ("token=", 8),
        ("api_key=", 8),
        ("client_secret=", 8),
        ("app_secret=", 8),
        ("Bearer ", 16),
        ("bearer ", 16),
    ];

    let mut scrubbed = input.to_string();

    for (prefix, min_len) in PREFIXES {
        let mut search_from = 0;

        while let Some(rel) = scrubbed[search_from..].find(prefix) {
            let start = search_from + rel;
            let content_start = start + prefix.len();
            let end = token_end(&scrubbed, content_start);
            let token_len = end.saturating_sub(content_start);

            if token_len < min_len {
                search_from = content_start;
                continue;
            }

            scrubbed.replace_range(start..end, "[REDACTED]");
            search_from = start + "[REDACTED]".len();
        }
    }

    scrubbed
}

pub fn sanitize_api_error(input: &str) -> String {
    let scrubbed = scrub_secret_patterns(input);

    if scrubbed.chars().count() <= MAX_API_ERROR_CHARS {
        return scrubbed;
    }

    let mut end = MAX_API_ERROR_CHARS;
    while end > 0 && !scrubbed.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &scrubbed[..end])
}

pub async fn api_error(provider: &str, response: reqwest::Response) -> anyhow::Error {
    let status = response.status();
    let body = response
        .text()
        .await
        .unwrap_or_else(|_| "<failed to read provider error body>".to_string());
    let sanitized = sanitize_api_error(&body);
    anyhow::anyhow!("{provider} API error ({status}): {sanitized}")
}

pub use config_provider::is_moonshot_alias;

pub fn create_provider(name: &str, api_key: Option<&str>) -> anyhow::Result<Box<dyn Provider>> {
    create_provider_with_options(name, api_key, &ProviderRuntimeOptions::default())
}

pub fn create_provider_with_options(
    name: &str,
    api_key: Option<&str>,
    options: &ProviderRuntimeOptions,
) -> anyhow::Result<Box<dyn Provider>> {
    validate_provider_name(name, &options.configured_provider_ids)?;
    let _ = api_key;
    Ok(Box::new(session_llm::SessionLlmProvider::with_options(options)))
}

fn validate_provider_name(name: &str, configured_provider_ids: &[String]) -> anyhow::Result<()> {
    let normalized = name.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        anyhow::bail!("Provider name must not be empty");
    }

    if let Some(url) = normalized.strip_prefix("custom:") {
        return validate_custom_provider_url("custom", url);
    }
    if let Some((prefix, url)) = normalized.split_once("-custom:") {
        if prefix.is_empty() {
            anyhow::bail!("Custom provider prefix must not be empty");
        }
        return validate_custom_provider_url(prefix, url);
    }

    let supported = matches!(
        normalized.as_str(),
        "shiju"
            | "openrouter"
            | "openai"
            | "openai-codex"
            | "anthropic"
            | "claude"
            | "google"
            | "gemini"
            | "deepseek"
            | "groq"
            | "xai"
            | "mistral"
            | "cohere"
            | "perplexity"
            | "ollama"
            | "lm-studio"
            | "moonshot"
            | "moonshot-intl"
            | "kimi"
            | "kimi-k2"
            | "kimi-k2-5"
            | "qwen"
            | "qwen-intl"
            | "dashscope"
            | "alibaba-cn"
            | "glm"
            | "glm-cn"
            | "zai"
            | "zai-cn"
            | "baidu"
            | "minimax"
            | "copilot"
    );
    if supported {
        return Ok(());
    }

    if configured_provider_ids
        .iter()
        .any(|provider_id| provider_id.trim().eq_ignore_ascii_case(&normalized))
    {
        return Ok(());
    }

    anyhow::bail!("Unknown provider: {name}");
}

fn validate_custom_provider_url(label: &str, url: &str) -> anyhow::Result<()> {
    let url = url.trim();
    if url.is_empty() {
        anyhow::bail!("{label} provider requires a URL");
    }
    match reqwest::Url::parse(url) {
        Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => Ok(()),
        Ok(parsed) => {
            anyhow::bail!("custom provider URL must use http/https, got '{}'", parsed.scheme())
        }
        Err(error) => anyhow::bail!("invalid custom provider URL: {error}"),
    }
}

pub fn create_provider_with_url(
    name: &str,
    api_key: Option<&str>,
    api_url: Option<&str>,
) -> anyhow::Result<Box<dyn Provider>> {
    create_provider_with_url_and_options(name, api_key, api_url, &ProviderRuntimeOptions::default())
}

pub fn create_provider_with_url_and_options(
    name: &str,
    api_key: Option<&str>,
    api_url: Option<&str>,
    options: &ProviderRuntimeOptions,
) -> anyhow::Result<Box<dyn Provider>> {
    let _ = api_url;
    create_provider_with_options(name, api_key, options)
}

pub fn create_resilient_provider(
    primary_name: &str,
    api_key: Option<&str>,
    api_url: Option<&str>,
    reliability: &config_reliability::ReliabilityConfig,
) -> anyhow::Result<Box<dyn Provider>> {
    create_resilient_provider_with_options(
        primary_name,
        api_key,
        api_url,
        reliability,
        &ProviderRuntimeOptions::default(),
    )
}

pub fn create_resilient_provider_with_options(
    primary_name: &str,
    api_key: Option<&str>,
    api_url: Option<&str>,
    _reliability: &config_reliability::ReliabilityConfig,
    options: &ProviderRuntimeOptions,
) -> anyhow::Result<Box<dyn Provider>> {
    create_provider_with_url_and_options(primary_name, api_key, api_url, options)
}

pub fn create_routed_provider(
    primary_name: &str,
    api_key: Option<&str>,
    api_url: Option<&str>,
    reliability: &config_reliability::ReliabilityConfig,
    model_routes: &[config_routing::ModelRouteConfig],
    default_model: &str,
) -> anyhow::Result<Box<dyn Provider>> {
    create_routed_provider_with_options(
        primary_name,
        api_key,
        api_url,
        reliability,
        model_routes,
        default_model,
        &ProviderRuntimeOptions::default(),
    )
}

pub fn create_routed_provider_with_options(
    primary_name: &str,
    api_key: Option<&str>,
    api_url: Option<&str>,
    reliability: &config_reliability::ReliabilityConfig,
    _model_routes: &[config_routing::ModelRouteConfig],
    _default_model: &str,
    options: &ProviderRuntimeOptions,
) -> anyhow::Result<Box<dyn Provider>> {
    create_resilient_provider_with_options(primary_name, api_key, api_url, reliability, options)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
mod native_search_capability_tests;
