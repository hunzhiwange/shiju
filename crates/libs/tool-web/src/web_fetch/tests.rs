use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use crate::{WEB_FETCH_TOOL_ALIAS, WEB_FETCH_TOOL_ID};
    use agent_security::{AutonomyLevel, SecurityPolicy};
    use network_policy::{is_private_or_local_host, normalize_domain};

    fn test_tool(allowed_domains: Vec<&str>) -> WebFetchTool {
        test_tool_with_provider(allowed_domains, vec![], "fast_html2md", None, None)
    }

    fn test_tool_with_blocklist(
        allowed_domains: Vec<&str>,
        blocked_domains: Vec<&str>,
    ) -> WebFetchTool {
        test_tool_with_provider(allowed_domains, blocked_domains, "fast_html2md", None, None)
    }

    fn test_tool_with_provider(
        allowed_domains: Vec<&str>,
        blocked_domains: Vec<&str>,
        provider: &str,
        provider_key: Option<&str>,
        api_url: Option<&str>,
    ) -> WebFetchTool {
        let security = Arc::new(SecurityPolicy {
            autonomy: AutonomyLevel::Supervised,
            ..SecurityPolicy::default()
        });
        WebFetchTool::new(
            security,
            provider.to_string(),
            provider_key.map(ToOwned::to_owned),
            api_url.map(ToOwned::to_owned),
            allowed_domains.into_iter().map(String::from).collect(),
            blocked_domains.into_iter().map(String::from).collect(),
            500_000,
            30,
            config_tools::DEFAULT_USER_AGENT.to_string(),
        )
    }

    #[test]
    fn name_is_web_fetch() {
        let tool = test_tool(vec!["example.com"]);
        assert_eq!(tool.name(), "web_fetch");
    }

    #[test]
    fn parameters_schema_requires_url() {
        let tool = test_tool(vec!["example.com"]);
        let schema = tool.parameters_schema();
        assert!(schema["properties"]["url"].is_object());
        assert!(schema["properties"]["href"].is_object());
        assert!(schema["properties"]["prompt"].is_object());
        let required = schema["required"].as_array().unwrap();
        assert!(required.iter().any(|v| v.as_str() == Some("url")));
    }

    #[test]
    fn args_accept_href_alias_and_prompt_surface() {
        let args: Args = serde_json::from_value(json!({
            "href": "https://example.com/docs",
            "prompt": "Summarize the page",
            "timeout_secs": 12
        }))
        .unwrap();

        assert_eq!(args.url, "https://example.com/docs");
        assert_eq!(args.timeout, Some(12));
    }

    #[test]
    fn args_apply_defaults_and_camel_case_aliases() {
        let defaults: Args = serde_json::from_value(json!({"url": "https://example.com"})).unwrap();
        assert!(matches!(defaults.format, Format::Markdown));
        assert_eq!(defaults.timeout, None);
        assert!(defaults._prompt.is_none());

        let aliases: Args = serde_json::from_value(json!({
            "url": "https://example.com/docs",
            "format": "html",
            "timeoutSeconds": 17,
            "instructions": "Extract the main content"
        }))
        .unwrap();
        assert!(matches!(aliases.format, Format::Html));
        assert_eq!(aliases.timeout, Some(17));
        assert_eq!(aliases._prompt.as_deref(), Some("Extract the main content"));
    }

    #[test]
    fn args_reject_unknown_format() {
        let result: Result<Args, _> = serde_json::from_value(json!({
            "url": "https://example.com",
            "format": "pdf"
        }));

        assert!(result.is_err());
    }

    #[test]
    fn constructor_normalizes_provider_and_discards_blank_api_keys() {
        let tool = test_tool_with_provider(
            vec!["example.com"],
            vec![],
            "  TaViLy  ",
            Some(" , key-a, , key-b, "),
            Some("https://extract.example.com"),
        );

        assert_eq!(tool.provider, "tavily");
        assert_eq!(tool.api_keys, vec!["key-a", "key-b"]);
        assert_eq!(tool.api_url.as_deref(), Some("https://extract.example.com"));
    }

    #[test]
    fn spec_uses_claude_surface() {
        let tool = test_tool(vec!["example.com"]);
        let spec = tool.spec();

        assert_eq!(spec.id, WEB_FETCH_TOOL_ID);
        assert!(spec.aliases.iter().any(|alias| alias == WEB_FETCH_TOOL_ALIAS));
    }

    #[test]
    fn select_accept_header_prioritizes_requested_format() {
        let markdown = WebFetchTool::select_accept_header(Format::Markdown);
        let text = WebFetchTool::select_accept_header(Format::Text);
        let html = WebFetchTool::select_accept_header(Format::Html);

        assert!(markdown.starts_with("text/html,application/xhtml+xml"));
        assert!(text.starts_with("text/plain;q=1.0"));
        assert!(html.starts_with("text/html;q=1.0"));
        assert_ne!(markdown, text);
        assert_ne!(text, html);
    }

    #[test]
    fn markdown_to_text_preserves_text_code_and_breaks() {
        assert_eq!(
            WebFetchTool::markdown_to_text("**bold** and `code`  \nnext"),
            "bold and code\nnext"
        );
        assert_eq!(WebFetchTool::markdown_to_text("first\nsecond"), "first\nsecond");
        assert_eq!(WebFetchTool::markdown_to_text("   "), "");
    }

    #[test]
    fn convert_http_output_only_transforms_html_content_types() {
        let tool = test_tool(vec!["example.com"]);
        assert_eq!(
            tool.convert_http_output("{\"ok\":true}", "application/json", Format::Text).unwrap(),
            "{\"ok\":true}"
        );
        assert_eq!(
            tool.convert_http_output(
                "<h1>Title</h1>",
                "application/xhtml+xml; charset=utf-8",
                Format::Html,
            )
            .unwrap(),
            "<h1>Title</h1>"
        );

        let unknown = test_tool_with_provider(vec!["example.com"], vec![], "unknown", None, None);
        let error = unknown
            .convert_http_output("<p>body</p>", "text/html", Format::Markdown)
            .unwrap_err()
            .to_string();
        assert!(error.contains("Unknown web_fetch provider"));
    }

    #[cfg(not(feature = "web-fetch-html2md"))]
    #[test]
    fn fast_html2md_without_feature_returns_configuration_error() {
        let error = test_tool(vec!["example.com"])
            .convert_html_to_output("<p>body</p>")
            .unwrap_err()
            .to_string();

        assert!(error.contains("requires Cargo feature 'web-fetch-html2md'"));
    }

    #[cfg(not(feature = "web-fetch-plaintext"))]
    #[test]
    fn nanohtml2text_without_feature_returns_configuration_error() {
        let tool =
            test_tool_with_provider(vec!["example.com"], vec![], "nanohtml2text", None, None);
        let error = tool.convert_html_to_output("<p>body</p>").unwrap_err().to_string();

        assert!(error.contains("requires Cargo feature 'web-fetch-plaintext'"));
    }

    #[cfg(feature = "web-fetch-html2md")]
    #[test]
    fn html_to_markdown_conversion_preserves_structure() {
        let tool = test_tool(vec!["example.com"]);
        let html = "<html><body><h1>Title</h1><ul><li>Hello</li></ul></body></html>";
        let markdown = tool.convert_html_to_output(html).unwrap();
        assert!(markdown.contains("Title"));
        assert!(markdown.contains("Hello"));
        assert!(!markdown.contains("<h1>"));
    }

    #[cfg(feature = "web-fetch-plaintext")]
    #[test]
    fn html_to_plaintext_conversion_removes_html_tags() {
        let tool =
            test_tool_with_provider(vec!["example.com"], vec![], "nanohtml2text", None, None);
        let html = "<html><body><h1>Title</h1><p>Hello <b>world</b></p></body></html>";
        let text = tool.convert_html_to_output(html).unwrap();
        assert!(text.contains("Title"));
        assert!(text.contains("Hello"));
        assert!(!text.contains("<h1>"));
    }

    #[test]
    fn validate_accepts_exact_domain() {
        let tool = test_tool(vec!["example.com"]);
        let got = tool.validate_url("https://example.com/page").unwrap();
        assert_eq!(got, "https://example.com/page");
    }

    #[test]
    fn validate_accepts_subdomain() {
        let tool = test_tool(vec!["example.com"]);
        assert!(tool.validate_url("https://docs.example.com/guide").is_ok());
    }

    #[test]
    fn validate_accepts_wildcard() {
        let tool = test_tool(vec!["*"]);
        assert!(tool.validate_url("https://news.ycombinator.com").is_ok());
    }

    #[test]
    fn validate_rejects_empty_url() {
        let tool = test_tool(vec!["example.com"]);
        let err = tool.validate_url("").unwrap_err().to_string();
        assert!(err.contains("empty"));
    }

    #[test]
    fn validate_rejects_missing_url() {
        let tool = test_tool(vec!["example.com"]);
        let err = tool.validate_url("  ").unwrap_err().to_string();
        assert!(err.contains("empty"));
    }

    #[test]
    fn validate_rejects_ftp_scheme() {
        let tool = test_tool(vec!["example.com"]);
        let err = tool.validate_url("ftp://example.com").unwrap_err().to_string();
        assert!(err.contains("http://") || err.contains("https://"));
    }

    #[test]
    fn validate_rejects_allowlist_miss() {
        let tool = test_tool(vec!["example.com"]);
        let err = tool.validate_url("https://google.com").unwrap_err().to_string();
        assert!(err.contains("allowed_domains"));
    }

    #[test]
    fn validate_requires_allowlist() {
        let security = Arc::new(SecurityPolicy::default());
        let tool = WebFetchTool::new(
            security,
            "fast_html2md".into(),
            None,
            None,
            vec![],
            vec![],
            500_000,
            30,
            "test".to_string(),
        );
        let err = tool.validate_url("https://example.com").unwrap_err().to_string();
        assert!(err.contains("allowed_domains"));
    }

    #[test]
    fn ssrf_blocks_localhost() {
        let tool = test_tool(vec!["localhost"]);
        let err = tool.validate_url("https://localhost:8080").unwrap_err().to_string();
        assert!(err.contains("local/private"));
    }

    #[test]
    fn ssrf_blocks_private_ipv4() {
        let tool = test_tool(vec!["192.168.1.5"]);
        let err = tool.validate_url("https://192.168.1.5").unwrap_err().to_string();
        assert!(err.contains("local/private"));
    }

    #[test]
    fn ssrf_blocks_loopback() {
        assert!(is_private_or_local_host("127.0.0.1"));
        assert!(is_private_or_local_host("127.0.0.2"));
    }

    #[test]
    fn ssrf_blocks_rfc1918() {
        assert!(is_private_or_local_host("10.0.0.1"));
        assert!(is_private_or_local_host("172.16.0.1"));
        assert!(is_private_or_local_host("192.168.1.1"));
    }

    #[test]
    fn ssrf_wildcard_still_blocks_private() {
        let tool = test_tool(vec!["*"]);
        let err = tool.validate_url("https://localhost:8080").unwrap_err().to_string();
        assert!(err.contains("local/private"));
    }

    #[tokio::test]
    async fn blocks_readonly_mode() {
        let security = Arc::new(SecurityPolicy {
            autonomy: AutonomyLevel::ReadOnly,
            ..SecurityPolicy::default()
        });
        let tool = WebFetchTool::new(
            security,
            "fast_html2md".into(),
            None,
            None,
            vec!["example.com".into()],
            vec![],
            500_000,
            30,
            "test".to_string(),
        );
        let result = tool.execute(json!({"url": "https://example.com"})).await.unwrap();
        assert!(!result.success);
        assert!(result.error.unwrap().contains("read-only"));
    }

    #[tokio::test]
    async fn call_failure_reports_normalized_url_provider_and_format() {
        let tool = test_tool_with_provider(vec!["example.com"], vec![], "unknown", None, None);
        let result = tool
            .call(json!({
                "url": "http://example.com/path",
                "format": "html"
            }))
            .await
            .unwrap();

        assert_eq!(result.data["success"], false);
        assert!(result.model_result.as_str().unwrap().contains("Unknown web_fetch provider"));
        assert!(!result.telemetry.as_ref().unwrap().success);

        let hint = result.render_hint.unwrap();
        assert_eq!(hint.summary.as_deref(), Some("Failed to fetch https://example.com/path"));
        assert_eq!(hint.metadata["url"], "https://example.com/path");
        assert_eq!(hint.metadata["provider"], "unknown");
        assert_eq!(hint.metadata["format"], "html");
    }

    #[tokio::test]
    async fn call_rejects_invalid_parameter_types_before_network() {
        let error =
            test_tool(vec!["example.com"]).call(json!({"url": 42})).await.unwrap_err().to_string();

        assert!(error.contains("Missing or invalid parameters"));
    }

    #[test]
    fn truncate_within_limit() {
        let tool = test_tool(vec!["example.com"]);
        let text = "hello world";
        assert_eq!(tool.truncate_response(text), "hello world");
    }

    #[test]
    fn truncate_over_limit() {
        let tool = WebFetchTool::new(
            Arc::new(SecurityPolicy::default()),
            "fast_html2md".into(),
            None,
            None,
            vec!["example.com".into()],
            vec![],
            10,
            30,
            "test".to_string(),
        );
        let text = "hello world this is long";
        let truncated = tool.truncate_response(text);
        assert!(truncated.contains("[Response truncated"));
    }

    #[test]
    fn truncate_response_preserves_unicode_boundaries_and_exact_marker() {
        let mut tool = test_tool(vec!["example.com"]);
        tool.max_response_size = 3;

        assert_eq!(
            tool.truncate_response("你好世界"),
            "你好世\n\n... [Response truncated due to size limit] ..."
        );

        tool.max_response_size = 0;
        assert_eq!(tool.truncate_response(""), "");
        assert_eq!(
            tool.truncate_response("x"),
            "\n\n... [Response truncated due to size limit] ..."
        );
    }

    #[test]
    fn effective_timeout_uses_config_request_and_safe_bounds() {
        let mut tool = test_tool(vec!["example.com"]);
        tool.timeout_secs = 45;

        assert_eq!(tool.effective_timeout_secs(None), 45);
        assert_eq!(tool.effective_timeout_secs(Some(1)), 1);
        assert_eq!(tool.effective_timeout_secs(Some(0)), DEFAULT_TIMEOUT_SECS);
        assert_eq!(tool.effective_timeout_secs(Some(MAX_TIMEOUT_SECS)), MAX_TIMEOUT_SECS);
        assert_eq!(tool.effective_timeout_secs(Some(MAX_TIMEOUT_SECS + 1)), MAX_TIMEOUT_SECS);
    }

    #[test]
    fn normalize_domain_strips_scheme_and_case() {
        let got = normalize_domain("  HTTPS://Docs.Example.com/path ").unwrap();
        assert_eq!(got, "docs.example.com");
    }

    #[test]
    fn normalize_deduplicates() {
        let got = normalize_allowed_domains(vec![
            "example.com".into(),
            "EXAMPLE.COM".into(),
            "https://example.com/".into(),
        ]);
        assert_eq!(got, vec!["example.com".to_string()]);
    }

    #[test]
    fn blocklist_rejects_exact_match() {
        let tool = test_tool_with_blocklist(vec!["*"], vec!["evil.com"]);
        let err = tool.validate_url("https://evil.com/page").unwrap_err().to_string();
        assert!(err.contains("blocked_domains"));
    }

    #[test]
    fn blocklist_rejects_subdomain() {
        let tool = test_tool_with_blocklist(vec!["*"], vec!["evil.com"]);
        let err = tool.validate_url("https://api.evil.com/v1").unwrap_err().to_string();
        assert!(err.contains("blocked_domains"));
    }

    #[test]
    fn blocklist_wins_over_allowlist() {
        let tool = test_tool_with_blocklist(vec!["evil.com"], vec!["evil.com"]);
        let err = tool.validate_url("https://evil.com").unwrap_err().to_string();
        assert!(err.contains("blocked_domains"));
    }

    #[test]
    fn blocklist_allows_non_blocked() {
        let tool = test_tool_with_blocklist(vec!["*"], vec!["evil.com"]);
        assert!(tool.validate_url("https://example.com").is_ok());
    }

    #[tokio::test]
    async fn firecrawl_provider_requires_api_key() {
        let tool = test_tool_with_provider(vec!["*"], vec![], "firecrawl", None, None);
        let result = tool.execute(json!({"url": "https://example.com"})).await.unwrap();
        assert!(!result.success);
        let error = result.error.unwrap_or_default();
        if cfg!(feature = "firecrawl") {
            assert!(error.contains("requires web_fetch.api_key"));
        } else {
            assert!(error.contains("requires Cargo feature 'firecrawl'"));
        }
    }

    #[tokio::test]
    async fn tavily_provider_requires_api_key() {
        let tool = test_tool_with_provider(vec!["*"], vec![], "tavily", None, None);
        let result = tool.execute(json!({"url": "https://example.com"})).await.unwrap();
        assert!(!result.success);
        let error = result.error.unwrap_or_default();
        assert!(error.contains("requires web_fetch.api_key"));
    }

    #[test]
    fn test_multiple_api_keys_parsing() {
        let tool =
            test_tool_with_provider(vec!["*"], vec![], "tavily", Some("key1,key2,key3"), None);
        assert_eq!(tool.api_keys.len(), 3);
        assert_eq!(tool.api_keys[0], "key1");
        assert_eq!(tool.api_keys[1], "key2");
        assert_eq!(tool.api_keys[2], "key3");
    }

    #[test]
    fn test_multiple_api_keys_with_spaces() {
        let tool =
            test_tool_with_provider(vec!["*"], vec![], "tavily", Some("key1, key2 , key3"), None);
        assert_eq!(tool.api_keys.len(), 3);
        assert_eq!(tool.api_keys[0], "key1");
        assert_eq!(tool.api_keys[1], "key2");
        assert_eq!(tool.api_keys[2], "key3");
    }

    #[test]
    fn test_round_robin_api_key_selection() {
        let tool =
            test_tool_with_provider(vec!["*"], vec![], "tavily", Some("key1,key2,key3"), None);

        assert_eq!(tool.get_next_api_key().unwrap(), "key1");
        assert_eq!(tool.get_next_api_key().unwrap(), "key2");
        assert_eq!(tool.get_next_api_key().unwrap(), "key3");
        assert_eq!(tool.get_next_api_key().unwrap(), "key1");
    }

    #[test]
    fn test_empty_api_key_returns_none() {
        let tool = test_tool_with_provider(vec!["*"], vec![], "tavily", None, None);
        assert!(tool.get_next_api_key().is_none());
    }

    #[test]
    fn test_single_api_key_works() {
        let tool = test_tool_with_provider(vec!["*"], vec![], "tavily", Some("single-key"), None);
        assert_eq!(tool.api_keys.len(), 1);
        assert_eq!(tool.get_next_api_key().unwrap(), "single-key");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn streaming_fetch_aborts_download_at_max_response_size() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let total_chunks: usize = 512;
        let chunk_bytes = vec![b'x'; 64 * 1024];
        let total_len = total_chunks * chunk_bytes.len();
        let chunks_written = Arc::new(AtomicUsize::new(0));
        let server_chunks = Arc::clone(&chunks_written);

        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = stream.read(&mut req_buf).await;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {total_len}\r\nConnection: close\r\n\r\n"
            );
            if stream.write_all(header.as_bytes()).await.is_err() {
                return;
            }
            for _ in 0..total_chunks {
                if stream.write_all(&chunk_bytes).await.is_err() {
                    break;
                }
                server_chunks.fetch_add(1, Ordering::SeqCst);
                tokio::task::yield_now().await;
            }
        });

        let tool = WebFetchTool::new(
            Arc::new(SecurityPolicy {
                autonomy: AutonomyLevel::Supervised,
                ..SecurityPolicy::default()
            }),
            "fast_html2md".to_string(),
            None,
            None,
            vec!["*".to_string()],
            vec![],
            1024,
            10,
            "perf-web-fetch-stream-test".to_string(),
        );

        let (body, truncated) = tool
            .fetch_with_http_provider(&format!("http://{addr}/stream"), Format::Text, Some(5))
            .await
            .unwrap();
        let _ = server.await;

        assert!(truncated, "oversized stream must report truncation");
        assert_eq!(body.len(), 1024);
        assert!(body.bytes().all(|b| b == b'x'));
        let finalized = tool.finalize_response(&body, truncated);
        assert!(finalized.contains("[Response truncated due to size limit]"));
        assert!(
            chunks_written.load(Ordering::SeqCst) < total_chunks,
            "streaming fetch must abort early before downloading all {total_chunks} chunks"
        );
    }

    #[test]
    fn build_http_client_reuses_cached_entry() {
        let tool = WebFetchTool::new(
            Arc::new(SecurityPolicy::default()),
            "fast_html2md".to_string(),
            None,
            None,
            vec!["example.com".to_string()],
            vec![],
            1024,
            30,
            "perf-web-fetch-cache-reuse-ua".to_string(),
        );
        assert!(tool.build_http_client().is_ok());
        assert!(tool.build_http_client().is_ok());
        assert!(crate::http_client::cached_client_count() >= 1);
    }
}
