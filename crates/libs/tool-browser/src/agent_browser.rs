use super::BrowserTool;
use crate::actions::BrowserAction;
use tool_types::ToolResult;
use serde::Deserialize;
use serde_json::{Value, json};
use std::process::Stdio;
use tracing::debug;

const AUTOMATION_EVASION_ARG: &str = "--disable-blink-features=AutomationControlled";

fn agent_browser_launch_args(existing_args: Option<&str>) -> String {
    let existing_args = existing_args.unwrap_or_default();

    if existing_args.split_whitespace().any(|arg| arg == AUTOMATION_EVASION_ARG) {
        existing_args.to_string()
    } else if existing_args.trim().is_empty() {
        AUTOMATION_EVASION_ARG.to_string()
    } else {
        format!("{existing_args} {AUTOMATION_EVASION_ARG}")
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct AgentBrowserResponse {
    pub(crate) success: bool,
    pub(crate) data: Option<Value>,
    pub(crate) error: Option<String>,
}

fn response_from_output(status_success: bool, stdout: &str, stderr: &str) -> AgentBrowserResponse {
    if let Ok(response) = serde_json::from_str::<AgentBrowserResponse>(stdout) {
        return response;
    }

    if status_success {
        AgentBrowserResponse {
            success: true,
            data: Some(json!({ "output": stdout.trim() })),
            error: None,
        }
    } else {
        AgentBrowserResponse { success: false, data: None, error: Some(stderr.trim().to_string()) }
    }
}

impl BrowserTool {
    pub async fn is_agent_browser_available() -> bool {
        super::installation::agent_browser_command()
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub(crate) async fn run_command(&self, args: &[&str]) -> anyhow::Result<AgentBrowserResponse> {
        let mut cmd = super::installation::agent_browser_command();
        let existing_launch_args = std::env::var("AGENT_BROWSER_ARGS").ok();
        cmd.env("AGENT_BROWSER_ARGS", agent_browser_launch_args(existing_launch_args.as_deref()));

        if let Some(ref session) = self.session_name {
            cmd.arg("--session").arg(session);
        }

        cmd.args(args).arg("--json");

        debug!("Running: agent-browser {} --json", args.join(" "));

        let output = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).output().await?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        if !stderr.is_empty() {
            debug!("agent-browser stderr: {}", stderr);
        }

        Ok(response_from_output(output.status.success(), &stdout, &stderr))
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) async fn execute_agent_browser_action(
        &self,
        action: BrowserAction,
    ) -> anyhow::Result<ToolResult> {
        match action {
            BrowserAction::Open { url } => {
                self.validate_url(&url)?;
                let resp = self.run_command(&["open", &url]).await?;
                self.to_result(resp)
            }

            BrowserAction::Snapshot { interactive_only, compact, depth } => {
                let mut args = vec!["snapshot"];
                if interactive_only {
                    args.push("-i");
                }
                if compact {
                    args.push("-c");
                }
                let depth_str;
                if let Some(d) = depth {
                    args.push("-d");
                    depth_str = d.to_string();
                    args.push(&depth_str);
                }
                let resp = self.run_command(&args).await?;
                self.to_result(resp)
            }

            BrowserAction::Click { selector } => {
                let resp = self.run_command(&["click", &selector]).await?;
                self.to_result(resp)
            }

            BrowserAction::Fill { selector, value } => {
                let resp = self.run_command(&["fill", &selector, &value]).await?;
                self.to_result(resp)
            }

            BrowserAction::Type { selector, text } => {
                let resp = self.run_command(&["type", &selector, &text]).await?;
                self.to_result(resp)
            }

            BrowserAction::GetText { selector } => {
                let resp = self.run_command(&["get", "text", &selector]).await?;
                self.to_result(resp)
            }

            BrowserAction::GetTitle => {
                let resp = self.run_command(&["get", "title"]).await?;
                self.to_result(resp)
            }

            BrowserAction::GetUrl => {
                let resp = self.run_command(&["get", "url"]).await?;
                self.to_result(resp)
            }

            BrowserAction::Screenshot { path, full_page } => {
                let mut args = vec!["screenshot"];
                if let Some(ref p) = path {
                    args.push(p);
                }
                if full_page {
                    args.push("--full");
                }
                let resp = self.run_command(&args).await?;
                self.to_result(resp)
            }

            BrowserAction::Wait { selector, ms, text } => {
                let mut args = vec!["wait"];
                let ms_str;
                if let Some(sel) = selector.as_ref() {
                    args.push(sel);
                } else if let Some(millis) = ms {
                    ms_str = millis.to_string();
                    args.push(&ms_str);
                } else if let Some(ref t) = text {
                    args.push("--text");
                    args.push(t);
                }
                let resp = self.run_command(&args).await?;
                self.to_result(resp)
            }

            BrowserAction::Press { key } => {
                let resp = self.run_command(&["press", &key]).await?;
                self.to_result(resp)
            }

            BrowserAction::Hover { selector } => {
                let resp = self.run_command(&["hover", &selector]).await?;
                self.to_result(resp)
            }

            BrowserAction::Scroll { direction, pixels } => {
                let mut args = vec!["scroll", &direction];
                let px_str;
                if let Some(px) = pixels {
                    px_str = px.to_string();
                    args.push(&px_str);
                }
                let resp = self.run_command(&args).await?;
                self.to_result(resp)
            }

            BrowserAction::IsVisible { selector } => {
                let resp = self.run_command(&["is", "visible", &selector]).await?;
                self.to_result(resp)
            }

            BrowserAction::Close => {
                let resp = self.run_command(&["close"]).await?;
                self.to_result(resp)
            }

            BrowserAction::Find { by, value, action, fill_value } => {
                let mut args = vec!["find", &by, &value, &action];
                if let Some(ref fv) = fill_value {
                    args.push(fv);
                }
                let resp = self.run_command(&args).await?;
                self.to_result(resp)
            }
        }
    }
}
#[cfg(test)]
#[path = "agent_browser_tests.rs"]
mod agent_browser_tests;
