use super::*;
use super::{display_browser_name, open_in_browser};
use agent_security::{AutonomyLevel, SecurityPolicy};
use network_policy::normalize_allowed_domains;
use network_policy::normalize_domain;
use serde_json::json;

fn test_tool(allowed_domains: Vec<&str>) -> BrowserOpenTool {
    let security = Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        ..SecurityPolicy::default()
    });
    BrowserOpenTool::new(
        security,
        allowed_domains.into_iter().map(String::from).collect(),
        "default".into(),
    )
}

#[test]
fn browser_open_new_normalizes_domains_and_preserves_browser_name() {
    let security = Arc::new(SecurityPolicy::default());
    let tool = BrowserOpenTool::new(
        security,
        vec![" HTTPS://Docs.Example.com/path ".into(), "docs.example.com".into()],
        "Firefox Developer Edition".into(),
    );

    assert_eq!(tool.allowed_domains, vec!["docs.example.com".to_string()]);
    assert_eq!(tool.browser_name, "Firefox Developer Edition");
}

#[test]
fn browser_open_spec_uses_claude_surface() {
    let tool = test_tool(vec!["example.com"]);
    let spec = tool.spec();

    assert_eq!(spec.id, BROWSER_OPEN_TOOL_ID);
    assert_eq!(spec.name, BROWSER_OPEN_TOOL_ID);
    assert_eq!(spec.display_name, BROWSER_OPEN_TOOL_ID);
    assert!(spec.aliases.iter().any(|alias| alias == BROWSER_OPEN_TOOL_ALIAS));
    assert_eq!(spec.input_schema, tool.parameters_schema());
    assert_eq!(spec.parameters, tool.parameters_schema());
    assert!(!spec.read_only);
    assert!(!spec.destructive);
    assert!(!spec.concurrency_safe);
    assert!(!spec.requires_user_interaction);
    assert!(spec.strict);
}

#[test]
fn browser_open_metadata_declares_one_required_url() {
    let tool = test_tool(vec!["example.com"]);

    assert_eq!(tool.name(), "browser_open");
    assert!(tool.description().contains("HTTPS URL"));
    assert!(tool.description().contains("`browser` tool"));
    assert_eq!(
        tool.parameters_schema(),
        json!({
            "type": "object",
            "properties": {
                "url": {
                    "type": "string",
                    "description": "HTTPS URL to open in the browser"
                }
            },
            "required": ["url"]
        })
    );
}

#[test]
fn normalize_domain_strips_scheme_path_and_case() {
    let got = normalize_domain("  HTTPS://Docs.Example.com/path ").unwrap();
    assert_eq!(got, "docs.example.com");
}

#[test]
fn normalize_allowed_domains_deduplicates() {
    let got = normalize_allowed_domains(vec![
        "example.com".into(),
        "EXAMPLE.COM".into(),
        "https://example.com/".into(),
    ]);
    assert_eq!(got, vec!["example.com".to_string()]);
}

#[test]
fn validate_accepts_exact_domain() {
    let tool = test_tool(vec!["example.com"]);
    let got = tool.validate_url("https://example.com/docs").unwrap();
    assert_eq!(got, "https://example.com/docs");
}

#[test]
fn validate_accepts_subdomain() {
    let tool = test_tool(vec!["example.com"]);
    assert!(tool.validate_url("https://api.example.com/v1").is_ok());
}

#[test]
fn validate_accepts_wildcard_allowlist_for_public_host() {
    let tool = test_tool(vec!["*"]);
    assert!(tool.validate_url("https://www.rust-lang.org").is_ok());
}

#[test]
fn validate_wildcard_allowlist_still_rejects_private_host() {
    let tool = test_tool(vec!["*"]);
    let err = tool.validate_url("https://localhost:8443").unwrap_err().to_string();
    assert!(err.contains("local/private"));
}

#[test]
fn validate_accepts_wildcard_subdomain_pattern() {
    let tool = test_tool(vec!["*.example.com"]);
    assert!(tool.validate_url("https://example.com").is_ok());
    assert!(tool.validate_url("https://sub.example.com").is_ok());
    assert!(tool.validate_url("https://other.com").is_err());
}

#[test]
fn validate_rejects_http() {
    let tool = test_tool(vec!["example.com"]);
    let err = tool.validate_url("http://example.com").unwrap_err().to_string();
    assert!(err.contains("https://"));
}

#[test]
fn validate_rejects_localhost() {
    let tool = test_tool(vec!["localhost"]);
    let err = tool.validate_url("https://localhost:8080").unwrap_err().to_string();
    assert!(err.contains("local/private"));
}

#[test]
fn validate_rejects_private_ipv4() {
    let tool = test_tool(vec!["192.168.1.5"]);
    let err = tool.validate_url("https://192.168.1.5").unwrap_err().to_string();
    assert!(err.contains("local/private"));
}

#[test]
fn validate_rejects_allowlist_miss() {
    let tool = test_tool(vec!["example.com"]);
    let err = tool.validate_url("https://google.com").unwrap_err().to_string();
    assert!(err.contains("allowed_domains"));
}

#[test]
fn validate_rejects_whitespace() {
    let tool = test_tool(vec!["example.com"]);
    let err = tool.validate_url("https://example.com/hello world").unwrap_err().to_string();
    assert!(err.contains("whitespace"));
}

#[test]
fn validate_rejects_userinfo() {
    let tool = test_tool(vec!["example.com"]);
    let err = tool.validate_url("https://user@example.com").unwrap_err().to_string();
    assert!(err.contains("userinfo"));
}

#[test]
fn validate_requires_allowlist() {
    let security = Arc::new(SecurityPolicy::default());
    let tool = BrowserOpenTool::new(security, vec![], "default".into());
    let err = tool.validate_url("https://example.com").unwrap_err().to_string();
    assert!(err.contains("allowed_domains"));
}

#[test]
fn display_browser_name_maps_known_default_and_custom_identifiers() {
    assert_eq!(display_browser_name("brave"), "Brave");
    assert_eq!(display_browser_name("chrome"), "Chrome");
    assert_eq!(display_browser_name("firefox"), "Firefox");
    assert_eq!(display_browser_name("default"), "system default browser");
    assert_eq!(display_browser_name(""), "system default browser");
    assert_eq!(display_browser_name("custom-browser"), "custom-browser");
}

#[tokio::test]
async fn open_in_browser_rejects_unsupported_browser_without_launching_process() {
    let err =
        open_in_browser("https://example.com", "Safari-Technology").await.unwrap_err().to_string();

    assert!(err.contains("Unsupported browser 'Safari-Technology'"));
    assert!(err.contains("default, new_window, new_tab, brave, chrome, or firefox"));
}

#[tokio::test]
async fn execute_rejects_missing_and_non_string_url_before_browser_launch() {
    let tool = test_tool(vec!["example.com"]);

    for input in [json!({}), json!({"url": 42})] {
        let err = tool.execute(input).await.unwrap_err().to_string();
        assert_eq!(err, "Missing 'url' parameter");
    }
}

#[tokio::test]
async fn execute_returns_validation_error_before_browser_launch() {
    let result =
        test_tool(vec!["example.com"]).execute(json!({"url": "http://example.com"})).await.unwrap();

    assert!(!result.success);
    assert!(result.output.is_empty());
    assert!(result.error.unwrap().contains("https://"));
}

#[tokio::test]
async fn execute_wraps_unsupported_browser_error_without_launching_process() {
    let security = Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        ..SecurityPolicy::default()
    });
    let tool = BrowserOpenTool::new(security, vec!["example.com".into()], "safari".into());

    let result = tool.execute(json!({"url": "https://example.com"})).await.unwrap();

    assert!(!result.success);
    assert!(result.output.is_empty());
    let error = result.error.unwrap();
    assert!(error.contains("Failed to open safari"));
    assert!(error.contains("Unsupported browser 'safari'"));
}

#[tokio::test]
async fn execute_blocks_readonly_mode() {
    let security =
        Arc::new(SecurityPolicy { autonomy: AutonomyLevel::ReadOnly, ..SecurityPolicy::default() });
    let tool = BrowserOpenTool::new(security, vec!["example.com".into()], "default".into());

    let result = tool.execute(json!({"url": "https://example.com"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap().contains("read-only"));
}

#[tokio::test]
async fn call_readonly_failure_returns_structured_render_hint() {
    let security =
        Arc::new(SecurityPolicy { autonomy: AutonomyLevel::ReadOnly, ..SecurityPolicy::default() });
    let tool = BrowserOpenTool::new(security, vec!["example.com".into()], "default".into());

    let result = tool.call(json!({"url": "https://example.com"})).await.unwrap();

    assert_eq!(
        result.data,
        json!({
            "success": false,
            "output": "",
            "error": "Action blocked: autonomy is read-only"
        })
    );
    assert_eq!(result.model_result, json!("Action blocked: autonomy is read-only"));
    assert!(result.content_blocks.is_empty());
    let hint = result.render_hint.unwrap();
    assert_eq!(hint.title.as_deref(), Some(BROWSER_OPEN_TOOL_ID));
    assert_eq!(hint.kind.as_deref(), Some("browser_open"));
    assert_eq!(hint.summary.as_deref(), Some("Failed to open URL in system default browser"));
    assert_eq!(hint.metadata, json!({"browser": "system default browser"}));
    assert!(!result.telemetry.unwrap().success);
}

#[tokio::test]
async fn call_validation_failure_returns_structured_render_hint_without_browser_launch() {
    let security = Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        ..SecurityPolicy::default()
    });
    let tool = BrowserOpenTool::new(security, vec!["example.com".into()], "chrome".into());

    let result = tool.call(json!({"url": "http://example.com"})).await.unwrap();

    assert!(!result.telemetry.unwrap().success);
    assert!(result.model_result.as_str().unwrap().contains("https://"));
    let hint = result.render_hint.unwrap();
    assert_eq!(hint.summary.as_deref(), Some("Failed to open URL in Chrome"));
    assert_eq!(hint.metadata, json!({"browser": "Chrome"}));
}

#[tokio::test]
async fn call_propagates_missing_url_error_before_browser_launch() {
    let err = test_tool(vec!["example.com"]).call(json!({})).await.unwrap_err().to_string();

    assert_eq!(err, "Missing 'url' parameter");
}
