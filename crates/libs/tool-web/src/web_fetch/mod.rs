use agent_security::SecurityPolicy;
use async_trait::async_trait;
use network_policy::{DomainPolicy, UrlSchemePolicy, normalize_allowed_domains, validate_url};
use pulldown_cmark::{Event, Parser};
use reqwest::header::ACCEPT;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tool_types::{Tool, ToolCallResult, ToolCallTelemetry, ToolRenderHint, ToolResult, ToolSpec};
use vw_api_tools::ToolResultContentDto;

const DEFAULT_TIMEOUT_SECS: u64 = 30;

const MAX_TIMEOUT_SECS: u64 = 120;

#[derive(Debug, Clone, Deserialize)]
struct Args {
    #[serde(alias = "href")]
    url: String,

    #[serde(default)]
    format: Format,

    #[serde(default, alias = "timeout_secs", alias = "timeoutSeconds")]
    timeout: Option<u64>,

    #[serde(default, rename = "prompt", alias = "instructions")]
    _prompt: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum Format {
    Text,

    #[default]
    Markdown,

    Html,
}

pub struct WebFetchTool {
    security: Arc<SecurityPolicy>,

    provider: String,

    api_keys: Vec<String>,

    api_url: Option<String>,

    allowed_domains: Vec<String>,

    blocked_domains: Vec<String>,

    max_response_size: usize,

    timeout_secs: u64,

    user_agent: String,

    key_index: Arc<AtomicUsize>,
}

impl WebFetchTool {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        security: Arc<SecurityPolicy>,
        provider: String,
        api_key: Option<String>,
        api_url: Option<String>,
        allowed_domains: Vec<String>,
        blocked_domains: Vec<String>,
        max_response_size: usize,
        timeout_secs: u64,
        user_agent: String,
    ) -> Self {
        let provider = provider.trim().to_lowercase();

        let api_keys = api_key
            .as_ref()
            .map(|keys| {
                keys.split(',').map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect()
            })
            .unwrap_or_default();

        Self {
            security,
            provider: if provider.is_empty() { "fast_html2md".to_string() } else { provider },
            api_keys,
            api_url,
            allowed_domains: normalize_allowed_domains(allowed_domains),
            blocked_domains: normalize_allowed_domains(blocked_domains),
            max_response_size,
            timeout_secs,
            user_agent: config_tools::resolve_user_agent(&user_agent),
            key_index: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn get_next_api_key(&self) -> Option<String> {
        if self.api_keys.is_empty() {
            return None;
        }
        let idx = self.key_index.fetch_add(1, Ordering::Relaxed) % self.api_keys.len();
        Some(self.api_keys[idx].clone())
    }

    fn validate_url(&self, raw_url: &str) -> anyhow::Result<String> {
        validate_url(
            raw_url,
            &DomainPolicy {
                allowed_domains: &self.allowed_domains,
                blocked_domains: &self.blocked_domains,
                allowed_field_name: "web_fetch.allowed_domains",
                blocked_field_name: Some("web_fetch.blocked_domains"),
                empty_allowed_message: "web_fetch tool is enabled but no allowed_domains are configured. Add web_fetch.allowed_domains in system settings",
                scheme_policy: UrlSchemePolicy::HttpOrHttps,
                ipv6_error_context: "web_fetch",
            },
        )
    }

    fn truncate_response(&self, text: &str) -> String {
        if text.len() > self.max_response_size {
            let mut truncated = text.chars().take(self.max_response_size).collect::<String>();
            truncated.push_str("\n\n... [Response truncated due to size limit] ...");
            truncated
        } else {
            text.to_string()
        }
    }

    fn effective_timeout_secs(&self, requested: Option<u64>) -> u64 {
        let base = requested.unwrap_or(self.timeout_secs);
        if base == 0 {
            tracing::warn!("web_fetch: timeout_secs is 0, using safe default of 30s");
            DEFAULT_TIMEOUT_SECS
        } else {
            base.min(MAX_TIMEOUT_SECS)
        }
    }

    #[allow(unused_variables)]
    fn convert_html_to_output(&self, body: &str) -> anyhow::Result<String> {
        match self.provider.as_str() {
            "fast_html2md" => {
                #[cfg(feature = "web-fetch-html2md")]
                {
                    Ok(html2md::parse_html(body))
                }
                #[cfg(not(feature = "web-fetch-html2md"))]
                {
                    anyhow::bail!(
                        "web_fetch provider 'fast_html2md' requires Cargo feature 'web-fetch-html2md'"
                    );
                }
            }
            "nanohtml2text" => {
                #[cfg(feature = "web-fetch-plaintext")]
                {
                    Ok(nanohtml2text::html2text(body))
                }
                #[cfg(not(feature = "web-fetch-plaintext"))]
                {
                    anyhow::bail!(
                        "web_fetch provider 'nanohtml2text' requires Cargo feature 'web-fetch-plaintext'"
                    );
                }
            }
            _ => anyhow::bail!(
                "Unknown web_fetch provider: '{}'. Set web_fetch.provider to 'fast_html2md', 'nanohtml2text', 'firecrawl', or 'tavily' in system settings",
                self.provider
            ),
        }
    }

    fn build_http_client(&self) -> anyhow::Result<reqwest::Client> {
        crate::http_client::cached_http_client(
            Some("tool.web_fetch"),
            crate::http_client::RedirectPolicyKind::None,
            Some(10),
            Some(self.user_agent.as_str()),
            true,
        )
    }

    fn finalize_response(&self, text: &str, stream_truncated: bool) -> String {
        if text.len() > self.max_response_size {
            self.truncate_response(text)
        } else if stream_truncated {
            format!("{text}\n\n... [Response truncated due to size limit] ...")
        } else {
            text.to_string()
        }
    }

    fn select_accept_header(format: Format) -> &'static str {
        match format {
            Format::Markdown => {
                "text/html,application/xhtml+xml,application/xml;q=0.9,text/markdown;q=0.8,text/plain;q=0.7,*/*;q=0.5"
            }
            Format::Text => "text/plain;q=1.0, text/markdown;q=0.9, text/html;q=0.8, */*;q=0.1",
            Format::Html => {
                "text/html;q=1.0, application/xhtml+xml;q=0.9, text/plain;q=0.8, text/markdown;q=0.7, */*;q=0.1"
            }
        }
    }

    fn markdown_to_text(markdown: &str) -> String {
        let mut out = String::new();
        for event in Parser::new(markdown) {
            match event {
                Event::Text(v) | Event::Code(v) => out.push_str(&v),
                Event::SoftBreak | Event::HardBreak => out.push('\n'),
                _ => {}
            }
        }
        out.trim().to_string()
    }

    fn convert_http_output(
        &self,
        body: &str,
        content_type: &str,
        format: Format,
    ) -> anyhow::Result<String> {
        let is_html =
            content_type.contains("text/html") || content_type.contains("application/xhtml+xml");

        if !is_html {
            return Ok(body.to_string());
        }

        match format {
            Format::Html => Ok(body.to_string()),
            Format::Markdown => self.convert_html_to_output(body),
            Format::Text => {
                let markdown = self.convert_html_to_output(body)?;
                Ok(Self::markdown_to_text(&markdown))
            }
        }
    }

    async fn fetch_with_http_provider(
        &self,
        url: &str,
        format: Format,
        timeout_secs: Option<u64>,
    ) -> anyhow::Result<(String, bool)> {
        let client = self.build_http_client()?;

        let request = client.get(url).header(ACCEPT, Self::select_accept_header(format));
        #[cfg(not(target_arch = "wasm32"))]
        let request =
            request.timeout(Duration::from_secs(self.effective_timeout_secs(timeout_secs)));
        let response = request.send().await?;

        if response.status().is_redirection() {
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| anyhow::anyhow!("Redirect response missing Location header"))?;

            let redirected_url = reqwest::Url::parse(url)
                .and_then(|base| base.join(location))
                .or_else(|_| reqwest::Url::parse(location))
                .map_err(|e| anyhow::anyhow!("Invalid redirect Location header: {e}"))?
                .to_string();

            self.validate_url(&redirected_url)?;
            return Ok((redirected_url, false));
        }

        let status = response.status();
        if !status.is_success() {
            anyhow::bail!(
                "HTTP {} {}",
                status.as_u16(),
                status.canonical_reason().unwrap_or("Unknown")
            );
        }

        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_lowercase();

        let is_html =
            content_type.contains("text/html") || content_type.contains("application/xhtml+xml");
        let is_supported = is_html
            || content_type.contains("text/plain")
            || content_type.contains("text/markdown")
            || content_type.contains("application/json")
            || content_type.is_empty();
        if !is_supported {
            anyhow::bail!(
                "Unsupported content type: {content_type}. web_fetch supports text/html, application/xhtml+xml, text/plain, text/markdown, and application/json."
            );
        }

        let download_limit = if is_html && !matches!(format, Format::Html) {
            let cap = (8 * 1024 * 1024).max(self.max_response_size);
            self.max_response_size
                .saturating_mul(4)
                .max(self.max_response_size.saturating_add(1))
                .min(cap)
        } else {
            self.max_response_size
        };
        let body = crate::http_client::read_response_text_bounded(response, download_limit).await?;
        let converted = self.convert_http_output(&body.text, &content_type, format)?;
        Ok((converted, body.truncated))
    }

    #[cfg(feature = "firecrawl")]
    async fn fetch_with_firecrawl(
        &self,
        url: &str,
        timeout_secs: Option<u64>,
    ) -> anyhow::Result<String> {
        let auth_token = self.get_next_api_key().ok_or_else(|| {
            anyhow::anyhow!(
                "web_fetch provider 'firecrawl' requires web_fetch.api_key in system settings"
            )
        })?;

        let api_url = self
            .api_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("https://api.firecrawl.dev");
        let endpoint = format!("{}/v1/scrape", api_url.trim_end_matches('/'));

        let request = self
            .build_http_client()?
            .post(endpoint)
            .header(reqwest::header::AUTHORIZATION, format!("Bearer {auth_token}"))
            .json(&json!({
                "url": url,
                "formats": ["markdown"],
                "onlyMainContent": true,
                "timeout": self.effective_timeout_secs(timeout_secs) * 1000
            }));
        #[cfg(not(target_arch = "wasm32"))]
        let request =
            request.timeout(Duration::from_secs(self.effective_timeout_secs(timeout_secs)));
        let response = request.send().await?;

        let status = response.status();
        let api_cap =
            self.max_response_size.saturating_mul(4).clamp(2 * 1024 * 1024, 16 * 1024 * 1024);
        let body = crate::http_client::read_response_text_bounded(response, api_cap).await?.text;

        if !status.is_success() {
            anyhow::bail!("Firecrawl scrape failed with status {}: {}", status.as_u16(), body);
        }

        let parsed: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| anyhow::anyhow!("Invalid Firecrawl response JSON: {e}"))?;

        if !parsed.get("success").and_then(serde_json::Value::as_bool).unwrap_or(false) {
            let error =
                parsed.get("error").and_then(serde_json::Value::as_str).unwrap_or("unknown error");
            anyhow::bail!("Firecrawl scrape failed: {error}");
        }

        let data = parsed
            .get("data")
            .ok_or_else(|| anyhow::anyhow!("Firecrawl response missing data field"))?;
        let output = data
            .get("markdown")
            .and_then(serde_json::Value::as_str)
            .or_else(|| data.get("html").and_then(serde_json::Value::as_str))
            .or_else(|| data.get("rawHtml").and_then(serde_json::Value::as_str))
            .unwrap_or("")
            .to_string();

        if output.trim().is_empty() {
            anyhow::bail!("Firecrawl returned empty content");
        }

        Ok(output)
    }

    #[cfg(not(feature = "firecrawl"))]
    #[allow(clippy::unused_async)]
    async fn fetch_with_firecrawl(
        &self,
        _url: &str,
        _timeout_secs: Option<u64>,
    ) -> anyhow::Result<String> {
        anyhow::bail!("web_fetch provider 'firecrawl' requires Cargo feature 'firecrawl'")
    }

    async fn fetch_with_tavily(
        &self,
        url: &str,
        timeout_secs: Option<u64>,
    ) -> anyhow::Result<String> {
        let api_key = self.get_next_api_key().ok_or_else(|| {
            anyhow::anyhow!(
                "web_fetch provider 'tavily' requires web_fetch.api_key in system settings"
            )
        })?;

        let api_url = self
            .api_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("https://api.tavily.com");

        let endpoint = format!("{}/extract", api_url.trim_end_matches('/'));

        let request = self.build_http_client()?.post(endpoint).json(&json!({
            "api_key": api_key,
            "urls": [url]
        }));
        #[cfg(not(target_arch = "wasm32"))]
        let request =
            request.timeout(Duration::from_secs(self.effective_timeout_secs(timeout_secs)));
        let response = request.send().await?;

        let status = response.status();
        let api_cap =
            self.max_response_size.saturating_mul(4).clamp(2 * 1024 * 1024, 16 * 1024 * 1024);
        let body = crate::http_client::read_response_text_bounded(response, api_cap).await?.text;

        if !status.is_success() {
            anyhow::bail!("Tavily extract failed with status {}: {}", status.as_u16(), body);
        }

        let parsed: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| anyhow::anyhow!("Invalid Tavily response JSON: {e}"))?;

        if let Some(error) = parsed.get("error").and_then(|e| e.as_str()) {
            anyhow::bail!("Tavily API error: {}", error);
        }

        let results = parsed
            .get("results")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| anyhow::anyhow!("Tavily response missing results array"))?;

        if results.is_empty() {
            anyhow::bail!("Tavily returned no results for URL: {}", url);
        }

        let result = &results[0];
        let output = result
            .get("raw_content")
            .and_then(serde_json::Value::as_str)
            .or_else(|| result.get("content").and_then(serde_json::Value::as_str))
            .unwrap_or("");

        if output.trim().is_empty() {
            anyhow::bail!("Tavily returned empty content for URL: {}", url);
        }

        Ok(output.to_string())
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for WebFetchTool {
    fn name(&self) -> &str {
        "web_fetch"
    }

    fn description(&self) -> &str {
        include_str!("./web_fetch.txt")
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "url": {
                    "type": "string",
                    "description": "HTTP or HTTPS URL to fetch"
                },
                "href": {
                    "type": "string",
                    "description": "Compatibility alias for url."
                },
                "prompt": {
                    "type": "string",
                    "description": "Optional extraction prompt. Currently accepted for compatibility; the fetch path still retrieves content by URL."
                },
                "format": {
                    "type": "string",
                    "enum": ["text", "markdown", "html"],
                    "default": "markdown",
                    "description": "Output format"
                },
                "timeout": {
                    "type": "number",
                    "description": "Optional request timeout in seconds, capped at 120"
                },
                "timeout_secs": {
                    "type": "number",
                    "description": "Compatibility alias for timeout."
                }
            },
            "required": ["url"]
        })
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new(crate::WEB_FETCH_TOOL_ID, self.description(), self.parameters_schema())
            .with_display_name(crate::WEB_FETCH_TOOL_ID)
            .with_aliases(vec![crate::WEB_FETCH_TOOL_ALIAS.to_string(), "webfetch".to_string()])
            .with_read_only(true)
            .with_destructive(false)
            .with_concurrency_safe(true)
            .with_requires_user_interaction(false)
            .with_strict(true)
    }

    async fn call(&self, input: Value) -> anyhow::Result<ToolCallResult> {
        let legacy = self.execute(input.clone()).await?;

        let args: Args = serde_json::from_value(input)
            .map_err(|e| anyhow::anyhow!("Missing or invalid parameters: {e}"))?;
        let raw_url = args.url.trim();
        let normalized_url = if let Some(rest) = raw_url.strip_prefix("http://") {
            format!("https://{rest}")
        } else {
            raw_url.to_string()
        };
        let url = if normalized_url.is_empty() {
            String::new()
        } else {
            self.validate_url(&normalized_url).unwrap_or(normalized_url)
        };
        let format = match args.format {
            Format::Text => "text",
            Format::Markdown => "markdown",
            Format::Html => "html",
        };

        if !legacy.success {
            let mut result = ToolCallResult::from_legacy_result(legacy);
            result.render_hint = Some(ToolRenderHint {
                title: Some(crate::WEB_FETCH_TOOL_ID.to_string()),
                kind: Some("web_fetch".to_string()),
                summary: Some(if url.is_empty() {
                    "Failed to fetch page".to_string()
                } else {
                    format!("Failed to fetch {url}")
                }),
                metadata: json!({
                    "url": url,
                    "provider": self.provider.clone(),
                    "format": format,
                }),
            });
            return Ok(result);
        }

        let content = legacy.output;
        let truncated = content.contains("[Response truncated due to size limit]");
        let preview: String = content.chars().take(400).collect();
        let data = json!({
            "url": url.clone(),
            "provider": self.provider.clone(),
            "format": format,
            "content": content.clone(),
            "truncated": truncated,
            "timeout_secs": self.effective_timeout_secs(args.timeout),
        });

        Ok(ToolCallResult {
            data,
            model_result: Value::String(content.clone()),
            content_blocks: vec![ToolResultContentDto::Json {
                value: json!({
                    "url": url.clone(),
                    "provider": self.provider.clone(),
                    "format": format,
                    "truncated": truncated,
                    "preview": preview,
                }),
            }],
            render_hint: Some(ToolRenderHint {
                title: Some(crate::WEB_FETCH_TOOL_ID.to_string()),
                kind: Some("web_fetch".to_string()),
                summary: Some(if url.is_empty() {
                    "Fetched web page".to_string()
                } else {
                    format!("Fetched {url}")
                }),
                metadata: json!({
                    "url": url,
                    "provider": self.provider.clone(),
                    "format": format,
                    "truncated": truncated,
                    "content_chars": content.chars().count(),
                }),
            }),
            telemetry: Some(ToolCallTelemetry { success: true, ..ToolCallTelemetry::default() }),
            ..ToolCallResult::default()
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let args: Args = serde_json::from_value(args)
            .map_err(|e| anyhow::anyhow!("Missing or invalid parameters: {e}"))?;

        let raw_url = args.url.trim();
        if raw_url.is_empty() {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Missing 'url' parameter".to_string()),
            });
        }

        if !self.security.can_act() {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Action blocked: autonomy is read-only".into()),
            });
        }

        let normalized_url = if let Some(rest) = raw_url.strip_prefix("http://") {
            format!("https://{rest}")
        } else {
            raw_url.to_string()
        };

        let url = match self.validate_url(&normalized_url) {
            Ok(v) => v,
            Err(e) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(e.to_string()),
                });
            }
        };

        let result = match self.provider.as_str() {
            "fast_html2md" | "nanohtml2text" => {
                self.fetch_with_http_provider(&url, args.format, args.timeout).await
            }
            "firecrawl" => {
                self.fetch_with_firecrawl(&url, args.timeout).await.map(|text| (text, false))
            }
            "tavily" => self.fetch_with_tavily(&url, args.timeout).await.map(|text| (text, false)),
            _ => Err(anyhow::anyhow!(
                "Unknown web_fetch provider: '{}'. Set web_fetch.provider to 'fast_html2md', 'nanohtml2text', 'firecrawl', or 'tavily' in system settings",
                self.provider
            )),
        };

        match result {
            Ok((output, stream_truncated)) => Ok(ToolResult {
                success: true,
                output: self.finalize_response(&output, stream_truncated),
                error: None,
            }),
            Err(e) => {
                Ok(ToolResult { success: false, output: String::new(), error: Some(e.to_string()) })
            }
        }
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
