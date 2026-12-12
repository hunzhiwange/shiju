use tool_types::{
    Tool, ToolCallResult, ToolCallTelemetry, ToolRenderHint, ToolResult, ToolSpec,
};
use network_policy::{
    DomainPolicy, UrlSchemePolicy, normalize_allowed_domains, validate_url,
};
use agent_security::SecurityPolicy;
use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use vw_api_tools::ToolResultContentDto;

pub const BROWSER_OPEN_TOOL_ID: &str = "BrowserOpen";
pub const BROWSER_OPEN_TOOL_ALIAS: &str = "browser_open";

pub struct BrowserOpenTool {
    security: Arc<SecurityPolicy>,
    allowed_domains: Vec<String>,
    browser_name: String,
}

impl BrowserOpenTool {
    pub fn new(
        security: Arc<SecurityPolicy>,
        allowed_domains: Vec<String>,
        browser_name: String,
    ) -> Self {
        Self { security, allowed_domains: normalize_allowed_domains(allowed_domains), browser_name }
    }

    fn validate_url(&self, raw_url: &str) -> anyhow::Result<String> {
        validate_url(
            raw_url,
            &DomainPolicy {
                allowed_domains: &self.allowed_domains,
                blocked_domains: &[],
                allowed_field_name: "browser.allowed_domains",
                blocked_field_name: None,
                empty_allowed_message: "Browser tool is enabled but no allowed_domains are configured. Add browser.allowed_domains in system settings",
                scheme_policy: UrlSchemePolicy::HttpsOnly,
                ipv6_error_context: "browser_open",
            },
        )
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for BrowserOpenTool {
    fn name(&self) -> &str {
        "browser_open"
    }

    fn description(&self) -> &str {
        "Open an approved HTTPS URL in the system browser. This tool only opens URLs and cannot interact with pages (click, type, or extract text); use the `browser` tool for DOM operations. Security constraints: allowlisted domains only, no local/private hosts, and no page fetching."
    }

    fn parameters_schema(&self) -> serde_json::Value {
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
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new(
            BROWSER_OPEN_TOOL_ID,
            self.description(),
            self.parameters_schema(),
        )
        .with_display_name(BROWSER_OPEN_TOOL_ID)
        .with_aliases(vec![BROWSER_OPEN_TOOL_ALIAS.to_string()])
        .with_read_only(false)
        .with_destructive(false)
        .with_concurrency_safe(false)
        .with_requires_user_interaction(false)
        .with_strict(true)
    }

    async fn call(&self, input: Value) -> anyhow::Result<ToolCallResult> {
        let legacy = self.execute(input.clone()).await?;
        let browser = display_browser_name(&self.browser_name).to_string();

        if !legacy.success {
            let mut result = ToolCallResult::from_legacy_result(legacy);
            result.render_hint = Some(ToolRenderHint {
                title: Some(BROWSER_OPEN_TOOL_ID.to_string()),
                kind: Some("browser_open".to_string()),
                summary: Some(format!("Failed to open URL in {browser}")),
                metadata: json!({ "browser": browser }),
            });
            return Ok(result);
        }

        let requested_url =
            input.get("url").and_then(Value::as_str).map(str::trim).unwrap_or_default();
        let url = if requested_url.is_empty() {
            String::new()
        } else {
            self.validate_url(requested_url).unwrap_or_else(|_| requested_url.to_string())
        };

        let data = json!({
            "url": url.clone(),
            "browser": browser.clone(),
        });

        Ok(ToolCallResult {
            data: data.clone(),
            model_result: Value::String(legacy.output),
            content_blocks: vec![ToolResultContentDto::Json { value: data.clone() }],
            render_hint: Some(ToolRenderHint {
                title: Some(BROWSER_OPEN_TOOL_ID.to_string()),
                kind: Some("browser_open".to_string()),
                summary: Some(if url.is_empty() {
                    format!("Opened URL in {browser}")
                } else {
                    format!("Opened {url}")
                }),
                metadata: json!({
                    "browser": browser,
                    "url": url,
                }),
            }),
            telemetry: Some(ToolCallTelemetry { success: true, ..ToolCallTelemetry::default() }),
            ..ToolCallResult::default()
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let url = args
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'url' parameter"))?;

        if !self.security.can_act() {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Action blocked: autonomy is read-only".into()),
            });
        }

        let url = match self.validate_url(url) {
            Ok(v) => v,
            Err(e) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(e.to_string()),
                });
            }
        };

        match open_in_browser(&url, &self.browser_name).await {
            Ok(()) => Ok(ToolResult {
                success: true,
                output: format!("Opened in {}: {}", display_browser_name(&self.browser_name), url),
                error: None,
            }),
            Err(e) => Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some(format!(
                    "Failed to open {}: {}",
                    display_browser_name(&self.browser_name),
                    e
                )),
            }),
        }
    }
}

fn display_browser_name(browser_name: &str) -> &str {
    match browser_name {
        "brave" => "Brave",
        "chrome" => "Chrome",
        "firefox" => "Firefox",
        "default" | "" => "system default browser",
        _ => browser_name,
    }
}

async fn open_in_browser(url: &str, browser_name: &str) -> anyhow::Result<()> {
    let normalized = browser_name.to_ascii_lowercase().replace('-', "_");

    match normalized.as_str() {
        "default" | "new_window" | "new_tab" | "" => open_system_default(url).await,
        "brave" => open_brave(url).await,
        "chrome" => open_chrome(url).await,
        "firefox" => open_firefox(url).await,
        _ => anyhow::bail!(
            "Unsupported browser '{browser_name}'. Use: default, new_window, new_tab, brave, chrome, or firefox"
        ),
    }
}

async fn open_system_default(url: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let status = tokio::process::Command::new("open").arg(url).status().await?;

        if status.success() {
            return Ok(());
        }
        anyhow::bail!("Failed to open URL with system default browser");
    }

    #[cfg(target_os = "linux")]
    {
        let commands = ["xdg-open", "gio open", "gnome-open", "kde-open"];
        let mut last_error = String::new();

        for cmd in commands {
            match tokio::process::Command::new(cmd).arg(url).status().await {
                Ok(status) if status.success() => return Ok(()),
                Ok(status) => {
                    last_error = format!("{cmd} exited with status {status}");
                }
                Err(e) => {
                    last_error = format!("{cmd} not runnable: {e}");
                }
            }
        }
        anyhow::bail!("{last_error}");
    }

    #[cfg(target_os = "windows")]
    {
        let status =
            tokio::process::Command::new("cmd").args(["/C", "start", "", url]).status().await?;

        if status.success() {
            return Ok(());
        }
        anyhow::bail!("cmd start exited with non-zero status");
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = url;
        anyhow::bail!("browser_open is not supported on this OS");
    }
}

async fn open_brave(url: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        for app in ["Brave Browser", "Brave"] {
            let status =
                tokio::process::Command::new("open").arg("-a").arg(app).arg(url).status().await;

            if let Ok(s) = status
                && s.success() {
                    return Ok(());
                }
        }
        anyhow::bail!(
            "Brave Browser was not found (tried macOS app names 'Brave Browser' and 'Brave')"
        );
    }

    #[cfg(target_os = "linux")]
    {
        let mut last_error = String::new();
        for cmd in ["brave-browser", "brave"] {
            match tokio::process::Command::new(cmd).arg(url).status().await {
                Ok(status) if status.success() => return Ok(()),
                Ok(status) => {
                    last_error = format!("{cmd} exited with status {status}");
                }
                Err(e) => {
                    last_error = format!("{cmd} not runnable: {e}");
                }
            }
        }
        anyhow::bail!("{last_error}");
    }

    #[cfg(target_os = "windows")]
    {
        let status = tokio::process::Command::new("cmd")
            .args(["/C", "start", "", "brave", url])
            .status()
            .await?;

        if status.success() {
            return Ok(());
        }

        anyhow::bail!("cmd start brave exited with status {status}");
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = url;
        anyhow::bail!("browser_open is not supported on this OS");
    }
}

async fn open_chrome(url: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        for app in ["Google Chrome", "Chrome"] {
            let status =
                tokio::process::Command::new("open").arg("-a").arg(app).arg(url).status().await;

            if let Ok(s) = status
                && s.success() {
                    return Ok(());
                }
        }
        anyhow::bail!(
            "Google Chrome was not found (tried macOS app names 'Google Chrome' and 'Chrome')"
        );
    }

    #[cfg(target_os = "linux")]
    {
        let mut last_error = String::new();
        for cmd in ["google-chrome", "chrome", "chromium", "chromium-browser"] {
            match tokio::process::Command::new(cmd).arg(url).status().await {
                Ok(status) if status.success() => return Ok(()),
                Ok(status) => {
                    last_error = format!("{cmd} exited with status {status}");
                }
                Err(e) => {
                    last_error = format!("{cmd} not runnable: {e}");
                }
            }
        }
        anyhow::bail!("{last_error}");
    }

    #[cfg(target_os = "windows")]
    {
        let status = tokio::process::Command::new("cmd")
            .args(["/C", "start", "", "chrome", url])
            .status()
            .await?;

        if status.success() {
            return Ok(());
        }

        anyhow::bail!("cmd start chrome exited with status {status}");
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = url;
        anyhow::bail!("browser_open is not supported on this OS");
    }
}

async fn open_firefox(url: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let status =
            tokio::process::Command::new("open").arg("-a").arg("Firefox").arg(url).status().await?;

        if status.success() {
            return Ok(());
        }

        anyhow::bail!("Firefox was not found");
    }

    #[cfg(target_os = "linux")]
    {
        let mut last_error = String::new();
        for cmd in ["firefox", "firefox-esr"] {
            match tokio::process::Command::new(cmd).arg(url).status().await {
                Ok(status) if status.success() => return Ok(()),
                Ok(status) => {
                    last_error = format!("{cmd} exited with status {status}");
                }
                Err(e) => {
                    last_error = format!("{cmd} not runnable: {e}");
                }
            }
        }
        anyhow::bail!("{last_error}");
    }

    #[cfg(target_os = "windows")]
    {
        let status = tokio::process::Command::new("cmd")
            .args(["/C", "start", "", "firefox", url])
            .status()
            .await?;

        if status.success() {
            return Ok(());
        }

        anyhow::bail!("cmd start firefox exited with status {status}");
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = url;
        anyhow::bail!("browser_open is not supported on this OS");
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
