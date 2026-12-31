use agent_security::SecurityPolicy;
use async_trait::async_trait;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tool_types::{Tool, ToolCallResult, ToolCallTelemetry, ToolRenderHint, ToolResult, ToolSpec};
use vw_api_tools::ToolResultContentDto;

static DDG_LINK_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<a[^>]*class="[^"]*result__a[^"]*"[^>]*href="([^"]+)"[^>]*>([\s\S]*?)</a>"#)
        .expect("valid DDG link regex")
});
static DDG_SNIPPET_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<a class="result__snippet[^"]*"[^>]*>([\s\S]*?)</a>"#)
        .expect("valid DDG snippet regex")
});
static HTML_TAG_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<[^>]+>").expect("valid HTML tag regex"));

#[derive(Debug, Clone, Serialize)]
struct SearchResultItem {
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    snippet: Option<String>,
}

pub struct WebSearchTool {
    security: Arc<SecurityPolicy>,
    provider: String,
    pub(crate) api_keys: Vec<String>,
    api_url: Option<String>,
    max_results: usize,
    timeout_secs: u64,
    user_agent: String,
    key_index: Arc<AtomicUsize>,
}

#[derive(Debug, Clone, Deserialize)]
struct Args {
    query: String,
    #[serde(default, alias = "numResults", alias = "num_results", alias = "max_results")]
    num: Option<usize>,
    #[serde(default, alias = "language", alias = "lang")]
    lr: Option<String>,
}

impl WebSearchTool {
    pub fn new(
        security: Arc<SecurityPolicy>,
        provider: String,
        api_key: Option<String>,
        api_url: Option<String>,
        max_results: usize,
        timeout_secs: u64,
        user_agent: String,
    ) -> Self {
        let api_keys = api_key
            .as_ref()
            .map(|keys| {
                keys.split(',').map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect()
            })
            .unwrap_or_default();

        Self {
            security,
            provider: provider.trim().to_lowercase(),
            api_keys,
            api_url,
            max_results: max_results.clamp(1, 10),
            timeout_secs: timeout_secs.max(1),
            user_agent: config_tools::resolve_user_agent(&user_agent),
            key_index: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn with_max_results(&self, max_results: usize) -> Self {
        Self {
            security: self.security.clone(),
            provider: self.provider.clone(),
            api_keys: self.api_keys.clone(),
            api_url: self.api_url.clone(),
            max_results: max_results.clamp(1, 10),
            timeout_secs: self.timeout_secs,
            user_agent: self.user_agent.clone(),
            key_index: self.key_index.clone(),
        }
    }

    fn resolve_serper_endpoint(&self, provider: &str) -> String {
        let default_endpoint = match provider {
            "bing" => "https://bing.serper.dev/search",
            _ => "https://google.serper.dev/search",
        };

        self.api_url
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                if value.ends_with("/search") {
                    value.to_string()
                } else {
                    format!("{}/search", value.trim_end_matches('/'))
                }
            })
            .unwrap_or_else(|| default_endpoint.to_string())
    }

    pub(crate) fn get_next_api_key(&self) -> Option<String> {
        if self.api_keys.is_empty() {
            return None;
        }
        let idx = self.key_index.fetch_add(1, Ordering::Relaxed) % self.api_keys.len();
        Some(self.api_keys[idx].clone())
    }

    fn provider_label(&self) -> String {
        match self.provider.as_str() {
            "ddg" | "duckduckgo" => "DuckDuckGo".to_string(),
            "brave" => "Brave".to_string(),
            "serper" => "Serper".to_string(),
            "google" => "Google".to_string(),
            "bing" => "Bing".to_string(),
            "firecrawl" => "Firecrawl".to_string(),
            "tavily" => "Tavily".to_string(),
            other => other.to_string(),
        }
    }

    fn parse_formatted_results(output: &str) -> (Option<String>, Vec<SearchResultItem>) {
        let mut lines = output.lines();
        let Some(first_line) = lines.next().map(str::trim) else {
            return (None, Vec::new());
        };

        if first_line.starts_with("No results found for:") {
            return (None, Vec::new());
        }

        let provider = first_line
            .rsplit_once("(via ")
            .and_then(|(_, rest)| rest.strip_suffix(')'))
            .map(ToOwned::to_owned);

        let mut results = Vec::<SearchResultItem>::new();
        let mut current: Option<SearchResultItem> = None;

        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            let is_result_header = trimmed
                .split_once('.')
                .and_then(|(idx, title)| idx.parse::<usize>().ok().map(|_| title.trim()))
                .filter(|title| !title.is_empty());

            if let Some(title) = is_result_header {
                if let Some(existing) = current.take() {
                    results.push(existing);
                }
                current =
                    Some(SearchResultItem { title: title.to_string(), url: None, snippet: None });
                continue;
            }

            let Some(current_item) = current.as_mut() else {
                continue;
            };

            if current_item.url.is_none()
                && (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
            {
                current_item.url = Some(trimmed.to_string());
                continue;
            }

            current_item.snippet = Some(match current_item.snippet.take() {
                Some(existing) if !existing.is_empty() => format!("{existing} {trimmed}"),
                _ => trimmed.to_string(),
            });
        }

        if let Some(existing) = current {
            results.push(existing);
        }

        (provider, results)
    }

    fn build_client(&self) -> anyhow::Result<reqwest::Client> {
        crate::http_client::cached_http_client(
            None,
            crate::http_client::RedirectPolicyKind::Default,
            None,
            Some(self.user_agent.as_str()),
            true,
        )
    }

    async fn search_duckduckgo(&self, query: &str) -> anyhow::Result<String> {
        let encoded_query = urlencoding::encode(query);
        let search_url = format!("https://html.duckduckgo.com/html/?q={}", encoded_query);

        let client = self.build_client()?;

        let request = client.get(&search_url).header(
            reqwest::header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        );
        #[cfg(not(target_arch = "wasm32"))]
        let request = request.timeout(Duration::from_secs(self.timeout_secs));
        let response = request.send().await.map_err(|e| anyhow::anyhow!(e.to_string()))?;

        if !response.status().is_success() {
            anyhow::bail!("DuckDuckGo search failed with status: {}", response.status());
        }

        let html = response.text().await.map_err(|e| anyhow::anyhow!(e.to_string()))?;
        self.parse_duckduckgo_results(&html, query)
    }

    pub(crate) fn parse_duckduckgo_results(
        &self,
        html: &str,
        query: &str,
    ) -> anyhow::Result<String> {
        let link_matches: Vec<_> =
            DDG_LINK_REGEX.captures_iter(html).take(self.max_results + 2).collect();

        let snippet_matches: Vec<_> =
            DDG_SNIPPET_REGEX.captures_iter(html).take(self.max_results + 2).collect();

        if link_matches.is_empty() {
            return Ok(format!("No results found for: {}", query));
        }

        let mut lines = vec![format!("Search results for: {} (via DuckDuckGo)", query)];

        let count = link_matches.len().min(self.max_results);

        for i in 0..count {
            let caps = &link_matches[i];
            let url_str = decode_ddg_redirect_url(&caps[1]);
            let title = strip_tags(&caps[2]);

            lines.push(format!("{}. {}", i + 1, title.trim()));
            lines.push(format!("   {}", url_str.trim()));

            if i < snippet_matches.len() {
                let snippet = strip_tags(&snippet_matches[i][1]);
                let snippet = snippet.trim();
                if !snippet.is_empty() {
                    lines.push(format!("   {}", snippet));
                }
            }
        }

        Ok(lines.join("\n"))
    }

    async fn search_brave(&self, query: &str) -> anyhow::Result<String> {
        let auth_token = self
            .get_next_api_key()
            .ok_or_else(|| anyhow::anyhow!("Brave API key not configured"))?;

        let encoded_query = urlencoding::encode(query);
        let search_url = format!(
            "https://api.search.brave.com/res/v1/web/search?q={}&count={}",
            encoded_query, self.max_results
        );

        let client = self.build_client()?;

        let request = client
            .get(&search_url)
            .header("Accept", "application/json")
            .header("X-Subscription-Token", auth_token);
        #[cfg(not(target_arch = "wasm32"))]
        let request = request.timeout(Duration::from_secs(self.timeout_secs));
        let response = request.send().await.map_err(|e| anyhow::anyhow!(e.to_string()))?;

        if !response.status().is_success() {
            anyhow::bail!("Brave search failed with status: {}", response.status());
        }

        let json: serde_json::Value =
            response.json().await.map_err(|e| anyhow::anyhow!(e.to_string()))?;
        self.parse_brave_results(&json, query)
    }

    fn parse_brave_results(&self, json: &serde_json::Value, query: &str) -> anyhow::Result<String> {
        let results = json
            .get("web")
            .and_then(|w| w.get("results"))
            .and_then(|r| r.as_array())
            .ok_or_else(|| anyhow::anyhow!("Invalid Brave API response"))?;

        if results.is_empty() {
            return Ok(format!("No results found for: {}", query));
        }

        let mut lines = vec![format!("Search results for: {} (via Brave)", query)];

        for (i, result) in results.iter().take(self.max_results).enumerate() {
            let title = result.get("title").and_then(|t| t.as_str()).unwrap_or("No title");
            let url = result.get("url").and_then(|u| u.as_str()).unwrap_or("");
            let description = result.get("description").and_then(|d| d.as_str()).unwrap_or("");

            lines.push(format!("{}. {}", i + 1, title));
            lines.push(format!("   {}", url));
            if !description.is_empty() {
                lines.push(format!("   {}", description));
            }
        }

        Ok(lines.join("\n"))
    }

    async fn search_serper(&self, query: &str, provider: &str) -> anyhow::Result<String> {
        let api_key = self.get_next_api_key().ok_or_else(|| {
            anyhow::anyhow!(
                "web_search provider '{}' requires web_search.api_key in system settings",
                provider
            )
        })?;

        let endpoint = self.resolve_serper_endpoint(provider);
        let client = self.build_client()?;
        let request = client
            .post(&endpoint)
            .header("X-API-KEY", api_key)
            .header(reqwest::header::ACCEPT, "application/json, text/plain, */*")
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .json(&json!({
                "q": query,
                "num": self.max_results,
            }));
        #[cfg(not(target_arch = "wasm32"))]
        let request = request.timeout(Duration::from_secs(self.timeout_secs));
        let response =
            request.send().await.map_err(|e| anyhow::anyhow!("{} search failed: {e}", provider))?;

        let status = response.status();
        let body = response.text().await.map_err(|e| anyhow::anyhow!(e.to_string()))?;

        if !status.is_success() {
            anyhow::bail!("{} search failed with status {}: {}", provider, status.as_u16(), body);
        }

        let parsed: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| anyhow::anyhow!("Invalid {} response JSON: {e}", provider))?;
        self.parse_serper_results(&parsed, query, provider)
    }

    pub(crate) fn parse_serper_results(
        &self,
        json: &serde_json::Value,
        query: &str,
        provider: &str,
    ) -> anyhow::Result<String> {
        let results = json
            .get("organic")
            .and_then(serde_json::Value::as_array)
            .or_else(|| json.get("results").and_then(serde_json::Value::as_array))
            .ok_or_else(|| {
                anyhow::anyhow!("Invalid {} response: missing results array", provider)
            })?;

        if results.is_empty() {
            return Ok(format!("No results found for: {}", query));
        }

        let provider_label = match provider {
            "bing" => "Bing",
            "google" => "Google",
            _ => "Serper",
        };

        let mut lines = vec![format!("Search results for: {} (via {})", query, provider_label)];

        for (i, result) in results.iter().take(self.max_results).enumerate() {
            let title =
                result.get("title").and_then(serde_json::Value::as_str).unwrap_or("No title");
            let url = result
                .get("link")
                .or_else(|| result.get("url"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let description = result
                .get("snippet")
                .or_else(|| result.get("description"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");

            lines.push(format!("{}. {}", i + 1, title));
            lines.push(format!("   {}", url));
            if !description.trim().is_empty() {
                lines.push(format!("   {}", description.trim()));
            }
        }

        Ok(lines.join("\n"))
    }

    #[cfg(feature = "firecrawl")]
    async fn search_firecrawl(&self, query: &str) -> anyhow::Result<String> {
        let auth_token = self.get_next_api_key().ok_or_else(|| {
            anyhow::anyhow!(
                "web_search provider 'firecrawl' requires web_search.api_key in system settings"
            )
        })?;

        let api_url = self
            .api_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("https://api.firecrawl.dev");
        let endpoint = format!("{}/v1/search", api_url.trim_end_matches('/'));
        let client = self.build_client()?;

        let request = client
            .post(endpoint)
            .header(reqwest::header::ACCEPT, "application/json, text/plain, */*")
            .header(reqwest::header::AUTHORIZATION, format!("Bearer {auth_token}"))
            .json(&json!({
                "query": query,
                "limit": self.max_results,
                "timeout": self.timeout_secs * 1000,
            }));
        #[cfg(not(target_arch = "wasm32"))]
        let request = request.timeout(Duration::from_secs(self.timeout_secs));
        let response =
            request.send().await.map_err(|e| anyhow::anyhow!("Firecrawl search failed: {e}"))?;
        let status = response.status();
        let body = response.text().await.map_err(|e| anyhow::anyhow!(e.to_string()))?;

        if !status.is_success() {
            anyhow::bail!("Firecrawl search failed with status {}: {}", status.as_u16(), body);
        }

        let parsed: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| anyhow::anyhow!("Invalid Firecrawl response JSON: {e}"))?;
        if !parsed.get("success").and_then(serde_json::Value::as_bool).unwrap_or(false) {
            let error =
                parsed.get("error").and_then(serde_json::Value::as_str).unwrap_or("unknown error");
            anyhow::bail!("Firecrawl search failed: {error}");
        }

        let results = parsed
            .get("data")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| anyhow::anyhow!("Firecrawl response missing data array"))?;

        if results.is_empty() {
            return Ok(format!("No results found for: {}", query));
        }

        let mut lines = vec![format!("Search results for: {} (via Firecrawl)", query)];

        for (i, result) in results.iter().take(self.max_results).enumerate() {
            let title =
                result.get("title").and_then(serde_json::Value::as_str).unwrap_or("No title");
            let url = result.get("url").and_then(serde_json::Value::as_str).unwrap_or("");
            let description =
                result.get("description").and_then(serde_json::Value::as_str).unwrap_or("");

            lines.push(format!("{}. {}", i + 1, title));
            lines.push(format!("   {}", url));
            if !description.trim().is_empty() {
                lines.push(format!("   {}", description.trim()));
            }
        }

        Ok(lines.join("\n"))
    }

    #[cfg(not(feature = "firecrawl"))]
    #[allow(clippy::unused_async)]
    async fn search_firecrawl(&self, _query: &str) -> anyhow::Result<String> {
        anyhow::bail!("web_search provider 'firecrawl' requires Cargo feature 'firecrawl'")
    }

    async fn search_tavily(&self, query: &str) -> anyhow::Result<String> {
        let api_key = self.get_next_api_key().ok_or_else(|| {
            anyhow::anyhow!(
                "web_search provider 'tavily' requires web_search.api_key in system settings"
            )
        })?;

        let api_url = self
            .api_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("https://api.tavily.com");

        let endpoint = format!("{}/search", api_url.trim_end_matches('/'));
        let client = self.build_client()?;

        let request = client
            .post(&endpoint)
            .header(reqwest::header::ACCEPT, "application/json, text/plain, */*")
            .json(&json!({
                "api_key": api_key,
                "query": query,
                "max_results": self.max_results,
                "search_depth": "basic",
                "include_answer": false,
                "include_raw_content": false,
                "include_images": false,
            }));
        #[cfg(not(target_arch = "wasm32"))]
        let request = request.timeout(Duration::from_secs(self.timeout_secs));
        let response =
            request.send().await.map_err(|e| anyhow::anyhow!("Tavily search failed: {e}"))?;

        let status = response.status();
        let body = response.text().await.map_err(|e| anyhow::anyhow!(e.to_string()))?;

        if !status.is_success() {
            anyhow::bail!("Tavily search failed with status {}: {}", status.as_u16(), body);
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
            return Ok(format!("No results found for: {}", query));
        }

        let mut lines = vec![format!("Search results for: {} (via Tavily)", query)];

        for (i, result) in results.iter().take(self.max_results).enumerate() {
            let title =
                result.get("title").and_then(serde_json::Value::as_str).unwrap_or("No title");
            let url = result.get("url").and_then(serde_json::Value::as_str).unwrap_or("");
            let content = result.get("content").and_then(serde_json::Value::as_str).unwrap_or("");

            lines.push(format!("{}. {}", i + 1, title));
            lines.push(format!("   {}", url));
            if !content.trim().is_empty() {
                lines.push(format!("   {}", content.trim()));
            }
        }

        Ok(lines.join("\n"))
    }
}

pub(crate) fn decode_ddg_redirect_url(raw_url: &str) -> String {
    if let Some(index) = raw_url.find("uddg=") {
        let encoded = &raw_url[index + 5..];
        let encoded = encoded.split('&').next().unwrap_or(encoded);
        if let Ok(decoded) = urlencoding::decode(encoded) {
            return decoded.into_owned();
        }
    }

    raw_url.to_string()
}

pub(crate) fn strip_tags(content: &str) -> String {
    HTML_TAG_REGEX.replace_all(content, "").to_string()
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for WebSearchTool {
    fn name(&self) -> &str {
        "web_search_tool"
    }

    fn description(&self) -> &str {
        "Search the web for information. Returns relevant results with titles, URLs, and descriptions. Use it for current information, news, or research topics."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "Search query. Be specific for better results."
                },
                "num": {
                    "type": "integer",
                    "description": "Compatibility field for the number of results to return, from 1 to 10."
                },
                "numResults": {
                    "type": "integer",
                    "description": "Compatibility alias for num."
                },
                "lr": {
                    "type": "string",
                    "description": "Optional language restriction hint, currently accepted for input compatibility."
                }
            },
            "required": ["query"]
        })
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new(crate::WEB_SEARCH_TOOL_ID, self.description(), self.parameters_schema())
            .with_display_name(crate::WEB_SEARCH_TOOL_ID)
            .with_aliases(vec![
                crate::WEB_SEARCH_TOOL_ALIAS.to_string(),
                "websearch".to_string(),
                "web_search".to_string(),
            ])
            .with_read_only(true)
            .with_destructive(false)
            .with_concurrency_safe(true)
            .with_requires_user_interaction(false)
            .with_strict(true)
    }

    async fn call(&self, input: Value) -> anyhow::Result<ToolCallResult> {
        let legacy = self.execute(input.clone()).await?;
        let args = serde_json::from_value::<Args>(input).ok();
        let query = args.as_ref().map(|args| args.query.trim().to_string()).unwrap_or_default();
        let requested_num = args.as_ref().and_then(|args| args.num).unwrap_or(self.max_results);
        let requested_lr = args.as_ref().and_then(|args| args.lr.clone()).unwrap_or_default();

        if !legacy.success {
            let mut result = ToolCallResult::from_legacy_result(legacy);
            result.render_hint = Some(ToolRenderHint {
                title: Some(crate::WEB_SEARCH_TOOL_ID.to_string()),
                kind: Some("web_search".to_string()),
                summary: Some(if query.is_empty() {
                    "Web search failed".to_string()
                } else {
                    format!("Web search failed for {query}")
                }),
                metadata: json!({
                    "query": query,
                    "provider": self.provider_label(),
                    "requested_num": requested_num,
                    "lr": requested_lr,
                }),
            });
            return Ok(result);
        }

        let raw = legacy.output;
        let (provider, results) = Self::parse_formatted_results(&raw);
        let provider = provider.unwrap_or_else(|| self.provider_label());
        let data = json!({
            "query": query.clone(),
            "provider": provider.clone(),
            "requested_num": requested_num,
            "lr": requested_lr.clone(),
            "results": results,
            "raw": raw.clone(),
        });

        Ok(ToolCallResult {
            data: data.clone(),
            model_result: Value::String(raw),
            content_blocks: vec![ToolResultContentDto::Json {
                value: json!({
                    "query": query.clone(),
                    "provider": provider.clone(),
                    "result_count": data
                        .get("results")
                        .and_then(Value::as_array)
                        .map(Vec::len)
                        .unwrap_or(0),
                    "results": data.get("results").cloned().unwrap_or(Value::Array(Vec::new())),
                }),
            }],
            render_hint: Some(ToolRenderHint {
                title: Some(crate::WEB_SEARCH_TOOL_ID.to_string()),
                kind: Some("web_search".to_string()),
                summary: Some(
                    if let Some(count) = data.get("results").and_then(Value::as_array).map(Vec::len)
                    {
                        if count == 0 {
                            if query.is_empty() {
                                "No search results".to_string()
                            } else {
                                format!("No results for {query}")
                            }
                        } else if query.is_empty() {
                            format!("Found {count} results")
                        } else {
                            format!("Found {count} results for {query}")
                        }
                    } else {
                        "Web search completed".to_string()
                    },
                ),
                metadata: json!({
                    "provider": provider,
                    "requested_num": requested_num,
                    "lr": requested_lr,
                    "result_count": data
                        .get("results")
                        .and_then(Value::as_array)
                        .map(Vec::len)
                        .unwrap_or(0),
                }),
            }),
            telemetry: Some(ToolCallTelemetry { success: true, ..ToolCallTelemetry::default() }),
            ..ToolCallResult::default()
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        if !self.security.can_act() {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Action blocked: autonomy is read-only".into()),
            });
        }

        let args: Args = serde_json::from_value(args)
            .map_err(|error| anyhow::anyhow!("Missing or invalid parameters: {error}"))?;
        let query = args.query.as_str();
        let search_tool = args
            .num
            .map(|requested| self.with_max_results(requested))
            .unwrap_or_else(|| self.with_max_results(self.max_results));

        if query.trim().is_empty() {
            anyhow::bail!("Search query cannot be empty");
        }

        tracing::info!("Searching web for: {}", query);

        let result = match search_tool.provider.as_str() {
            "duckduckgo" | "ddg" => search_tool.search_duckduckgo(query).await?,
            "brave" => search_tool.search_brave(query).await?,
            "serper" | "google" => {
                search_tool.search_serper(query, search_tool.provider.as_str()).await?
            }
            "bing" => search_tool.search_serper(query, "bing").await?,
            "firecrawl" => search_tool.search_firecrawl(query).await?,
            "tavily" => search_tool.search_tavily(query).await?,
            _ => anyhow::bail!(
                "Unknown search provider: '{}'. Set web_search.provider to 'duckduckgo', 'brave', 'serper', 'google', 'bing', 'firecrawl', or 'tavily' in system settings",
                search_tool.provider
            ),
        };

        Ok(ToolResult { success: true, output: result, error: None })
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
