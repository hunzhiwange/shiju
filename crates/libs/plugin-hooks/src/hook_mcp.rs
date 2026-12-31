use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    path::Path,
    sync::{Arc, LazyLock},
    time::Duration,
};

static TEMPLATE_RE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\$\{([^{}]+)\}").expect("valid MCP hook template regex"));

pub fn expand(value: &Value, event: &Value) -> Result<Value> {
    Ok(match value {
        Value::Object(map) => Value::Object(
            map.iter().map(|(k, v)| Ok((k.clone(), expand(v, event)?))).collect::<Result<_>>()?,
        ),
        Value::Array(items) => {
            Value::Array(items.iter().map(|v| expand(v, event)).collect::<Result<_>>()?)
        }
        Value::String(text) => {
            if !text.contains("${") {
                return Ok(Value::String(text.clone()));
            }
            let pattern = &*TEMPLATE_RE;
            let resolve = |path: &str| -> Result<Value> {
                let mut current = event;
                for part in path.split('.') {
                    current = current.get(part).context("missing MCP hook template field")?;
                }
                Ok(current.clone())
            };
            if let Some(capture) = pattern.captures(text)
                && capture.get(0).unwrap().as_str() == text
            {
                resolve(&capture[1])?
            } else {
                let mut output = String::new();
                let mut previous = 0;
                for capture in pattern.captures_iter(text) {
                    let matched = capture.get(0).unwrap();
                    output.push_str(&text[previous..matched.start()]);
                    let value = resolve(&capture[1])?;
                    output.push_str(
                        &value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string()),
                    );
                    previous = matched.end();
                }
                output.push_str(&text[previous..]);
                Value::String(output)
            }
        }
        _ => value.clone(),
    })
}

pub async fn execute<H: crate::host::HookHost>(
    root: &Path,
    handler: &super::hook_manifest::CodexHookHandler,
    event: &Value,
) -> Result<Vec<u8>> {
    use super::hook_manifest::CodexHookHandler;
    use tool_mcp::mcp_tool::{McpTool, discover_mcp_tool_specs, mcp_tool_id};
    use tool_types::Tool;
    let CodexHookHandler::McpTool { server, tool, input, timeout, .. } = handler else {
        anyhow::bail!("expected MCP hook")
    };
    ensure!(!server.trim().is_empty() && !tool.trim().is_empty(), "empty MCP hook target");
    let context = tool_context::context::current_tool_use_context::<H>()
        .context("MCP hook requires active turn")?;
    let workspace = context.workspace_root().context("MCP hook requires workspace")?;
    let timeout = if event["hook_event_name"] == "Interrupt" {
        timeout.unwrap_or(1).clamp(1, 3)
    } else {
        timeout.unwrap_or(5).max(1)
    };
    let duration = Duration::from_secs(timeout);
    let execution = async {
        let config = H::load_config(Some(std::path::Path::new(&workspace))).await?;
        let selected = config
            .mcp_servers
            .iter()
            .find(|candidate| {
                if let agent_client_protocol::McpServer::Http(http) = candidate {
                    return H::hook_source_matches(http, root, server).unwrap_or(false);
                }
                false
            })
            .context("authorized public MCP hook server unavailable for this plugin")?
            .clone();
        let name = mcp_client::server_name(&selected).to_owned();
        let pool = H::connections(context.session(), &workspace);
        let query_name = name.clone();
        let specs = H::with_peer(&pool, &selected, Some(duration), |peer| {
            Box::pin(async move { discover_mcp_tool_specs(peer, &query_name, None, &[]).await })
        })
        .await?;
        let id = mcp_tool_id(&name, tool)?;
        let spec =
            specs.into_iter().find(|spec| spec.id == id).context("MCP hook tool unavailable")?;
        let bound: Box<dyn Tool> =
            Box::new(McpTool::<H>::from_session_server(selected, tool, spec, pool, Some(duration)));
        let input = expand(&Value::Object(input.clone()), event)?;
        let isolated =
            Arc::new(context.as_ref().clone().with_hook_runner(Arc::new(H::new_runner())));
        let result =
            tool_context::executor::execute_tool_from_registry(&[bound], &id, input, isolated)
                .await?;
        ensure!(result.result.is_success(), "MCP hook tool failed");
        Ok(result.result.model_text().into_bytes())
    };
    tokio::time::timeout(duration, execution).await.context("MCP hook timed out")?
}
