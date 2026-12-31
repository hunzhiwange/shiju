use agent_security::SecurityPolicy;
use async_trait::async_trait;
use network_policy::{DomainPolicy, UrlSchemePolicy, validate_url};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tool_types::{Tool, ToolCallResult, ToolCallTelemetry, ToolRenderHint, ToolResult, ToolSpec};
use vw_api_tools::ToolResultContentDto;

const EXA_MCP_URL: &str = "https://mcp.exa.ai/mcp";

const DEFAULT_TIMEOUT_MS: u64 = 25_000;

#[derive(Debug, Clone, Deserialize)]
struct Args {
    query: Option<String>,
    #[serde(
        rename = "numResults",
        default,
        alias = "num",
        alias = "num_results",
        alias = "max_results"
    )]
    num_results: Option<u32>,
    livecrawl: Option<String>,
    #[serde(rename = "type")]
    search_type: Option<String>,
    #[serde(rename = "contextMaxCharacters")]
    context_max_characters: Option<u32>,
    #[serde(default, alias = "language", alias = "lang")]
    lr: Option<String>,
}

pub struct WebSearchTool {
    security: Arc<SecurityPolicy>,
    default_num_results: u32,
    timeout_ms: u64,
}

impl WebSearchTool {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        security: Arc<SecurityPolicy>,
        _provider: String,
        _api_key: Option<String>,
        _api_url: Option<String>,
        max_results: usize,
        timeout_secs: u64,
        _user_agent: String,
    ) -> Self {
        let default_num_results = u32::try_from(max_results.clamp(1, 10)).unwrap_or(10);
        let timeout_ms = if timeout_secs == 0 { DEFAULT_TIMEOUT_MS } else { timeout_secs * 1000 };
        Self { security, default_num_results, timeout_ms }
    }

    fn schema() -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "query": { "type": "string" },
                "num": { "type": "number" },
                "numResults": { "type": "number" },
                "lr": { "type": "string" },
                "livecrawl": { "type": "string", "enum": ["fallback", "preferred"] },
                "type": { "type": "string", "enum": ["auto", "fast", "deep"] },
                "contextMaxCharacters": { "type": "number" }
            },
            "required": ["query"]
        })
    }

    fn validate_exa_endpoint(&self) -> anyhow::Result<String> {
        validate_url(
            EXA_MCP_URL,
            &DomainPolicy {
                allowed_domains: &["mcp.exa.ai".to_string()],
                blocked_domains: &[],
                allowed_field_name: "websearch.allowed_domains",
                blocked_field_name: None,
                empty_allowed_message: "websearch endpoint allowlist is empty",
                scheme_policy: UrlSchemePolicy::HttpsOnly,
                ipv6_error_context: "websearch",
            },
        )
    }

    pub(crate) fn parse_sse_first_text(response_text: &str) -> Option<String> {
        for line in response_text.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("data: ") else {
                continue;
            };

            let Ok(value) = serde_json::from_str::<serde_json::Value>(rest) else {
                continue;
            };

            let Some(text) = value
                .get("result")
                .and_then(|r| r.get("content"))
                .and_then(|c| c.as_array())
                .and_then(|arr| arr.first())
                .and_then(|item| item.get("text"))
                .and_then(|t| t.as_str())
            else {
                continue;
            };

            if !text.is_empty() {
                return Some(text.to_string());
            }
        }
        None
    }

    fn parse_numbered_results(output: &str) -> Vec<Value> {
        let mut lines = output.lines();
        let Some(first_line) = lines.next().map(str::trim) else {
            return Vec::new();
        };
        if !first_line.starts_with("Search results for:") {
            return Vec::new();
        }

        let mut results = Vec::<Value>::new();
        let mut current_title: Option<String> = None;
        let mut current_url: Option<String> = None;
        let mut current_snippet: Option<String> = None;

        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            if let Some((index, title)) = trimmed.split_once('.')
                && index.parse::<usize>().is_ok()
                && !title.trim().is_empty()
            {
                if let Some(title) = current_title.take() {
                    results.push(json!({
                        "title": title,
                        "url": current_url.take(),
                        "snippet": current_snippet.take(),
                    }));
                }
                current_title = Some(title.trim().to_string());
                continue;
            }

            if current_title.is_none() {
                continue;
            }

            if current_url.is_none()
                && (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
            {
                current_url = Some(trimmed.to_string());
                continue;
            }

            current_snippet = Some(match current_snippet.take() {
                Some(existing) if !existing.is_empty() => format!("{existing} {trimmed}"),
                _ => trimmed.to_string(),
            });
        }

        if let Some(title) = current_title {
            results.push(json!({
                "title": title,
                "url": current_url,
                "snippet": current_snippet,
            }));
        }

        results
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for WebSearchTool {
    fn name(&self) -> &str {
        "web_search_tool"
    }

    fn description(&self) -> &str {
        include_str!("websearch.txt")
    }

    fn parameters_schema(&self) -> serde_json::Value {
        Self::schema()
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
        let parsed_args = serde_json::from_value::<Args>(input).ok();
        let query = parsed_args
            .as_ref()
            .and_then(|args| args.query.clone())
            .map(|value| value.trim().to_string())
            .unwrap_or_default();
        let requested_lr =
            parsed_args.as_ref().and_then(|args| args.lr.clone()).unwrap_or_default();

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
                    "provider": "Exa",
                    "query": query,
                    "lr": requested_lr,
                }),
            });
            return Ok(result);
        }

        let raw = legacy.output;
        let results = Self::parse_numbered_results(&raw);
        let result_count = results.len();
        let data = json!({
            "query": query.clone(),
            "provider": "Exa",
            "lr": requested_lr.clone(),
            "results": results.clone(),
            "raw": raw.clone(),
        });

        Ok(ToolCallResult {
            data,
            model_result: Value::String(raw),
            content_blocks: vec![ToolResultContentDto::Json {
                value: json!({
                    "query": query.clone(),
                    "provider": "Exa",
                    "result_count": result_count,
                    "results": results,
                }),
            }],
            render_hint: Some(ToolRenderHint {
                title: Some(crate::WEB_SEARCH_TOOL_ID.to_string()),
                kind: Some("web_search".to_string()),
                summary: Some(if result_count == 0 {
                    if query.is_empty() {
                        "Web search completed".to_string()
                    } else {
                        format!("Web search completed for {query}")
                    }
                } else if query.is_empty() {
                    format!("Found {result_count} results")
                } else {
                    format!("Found {result_count} results for {query}")
                }),
                metadata: json!({
                    "provider": "Exa",
                    "lr": requested_lr,
                    "result_count": result_count,
                }),
            }),
            telemetry: Some(ToolCallTelemetry { success: true, ..ToolCallTelemetry::default() }),
            ..ToolCallResult::default()
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let args: Args = serde_json::from_value(args)
            .map_err(|e| anyhow::anyhow!("Missing or invalid parameters: {e}"))?;

        let query = args.query.as_deref().map(str::trim).unwrap_or_default().to_string();
        if query.is_empty() {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("query cannot be empty".to_string()),
            });
        }

        let livecrawl = args.livecrawl.as_deref().unwrap_or("fallback");
        if !matches!(livecrawl, "fallback" | "preferred") {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("livecrawl must be 'fallback' or 'preferred'".to_string()),
            });
        }

        let search_type = args.search_type.as_deref().unwrap_or("auto");
        if !matches!(search_type, "auto" | "fast" | "deep") {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("type must be 'auto', 'fast', or 'deep'".to_string()),
            });
        }

        if !self.security.can_act() {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Action blocked: autonomy is read-only".into()),
            });
        }

        let endpoint = match self.validate_exa_endpoint() {
            Ok(url) => url,
            Err(e) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(e.to_string()),
                });
            }
        };

        let num_results = args.num_results.unwrap_or(self.default_num_results);
        let request_body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "web_search_exa",
                "arguments": {
                    "query": query,
                    "type": search_type,
                    "numResults": num_results,
                    "livecrawl": livecrawl,
                    "contextMaxCharacters": args.context_max_characters,
                }
            }
        });

        let client = crate::http_client::cached_http_client(
            None,
            crate::http_client::RedirectPolicyKind::Default,
            None,
            None,
            false,
        )?;

        let request = client
            .post(&endpoint)
            .header(reqwest::header::ACCEPT, "application/json, text/event-stream")
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .json(&request_body);
        #[cfg(not(target_arch = "wasm32"))]
        let request = request.timeout(Duration::from_millis(self.timeout_ms));

        let response = match request.send().await {
            Ok(resp) => resp,
            Err(e) => {
                let is_timeout = {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        e.is_timeout()
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        false
                    }
                };
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(if is_timeout {
                        "search request timed out".to_string()
                    } else {
                        e.to_string()
                    }),
                });
            }
        };

        let status = response.status();
        let body = response.text().await.unwrap_or_default();

        if !status.is_success() {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some(format!("search error ({}): {}", status.as_u16(), body)),
            });
        }

        let output = Self::parse_sse_first_text(&body)
            .unwrap_or_else(|| "No search results found. Try refining your query.".to_string());

        Ok(ToolResult { success: true, output, error: None })
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
