use super::*;
use super::approval_target_label;


#[cfg(not(target_arch = "wasm32"))]
fn parse_runtime_config(contents: &str, config_path: &Path) -> Result<Config> {
    let mut parsed: Config = if contents.trim_start().starts_with('{') {
        serde_json::from_str(contents)
            .with_context(|| format!("Failed to parse {}", config_path.display()))?
    } else {
        toml::from_str(contents)
            .with_context(|| format!("Failed to parse {}", config_path.display()))?
    };
    parsed.config_path = config_path.to_path_buf();
    Ok(parsed)
}

#[cfg(not(target_arch = "wasm32"))]
async fn save_approval_lists(contents: &str, path: &Path, config: &Config) -> Result<()> {
    let mut payload: serde_json::Value = if contents.trim_start().starts_with('{') {
        serde_json::from_str(contents)?
    } else {
        serde_json::to_value(toml::from_str::<toml::Value>(contents)?)?
    };
    payload["autonomy"]["auto_approve"] = serde_json::to_value(&config.autonomy.auto_approve)?;
    payload["autonomy"]["always_ask"] = serde_json::to_value(&config.autonomy.always_ask)?;
    let encoded = serde_json::to_string_pretty(&payload)?;
    tokio::fs::write(path, encoded)
        .await
        .with_context(|| format!("Failed to save {}", path.display()))
}

#[cfg(target_arch = "wasm32")]
pub async fn persist_non_cli_approval_to_config(
    _ctx: &ChannelRuntimeContext,
    _tool_name: &str,
) -> Result<Option<PathBuf>> {
    Ok(None)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn persist_non_cli_approval_to_config(
    ctx: &ChannelRuntimeContext,
    tool_name: &str,
) -> Result<Option<PathBuf>> {
    let Some(config_path) = runtime_config_path(ctx) else {
        return Ok(None);
    };

    let contents = tokio::fs::read_to_string(&config_path)
        .await
        .with_context(|| format!("Failed to read {}", config_path.display()))?;
    let mut parsed = parse_runtime_config(&contents, &config_path)?;

    let mut changed = false;
    if !parsed.autonomy.auto_approve.iter().any(|entry| entry == tool_name) {
        parsed.autonomy.auto_approve.push(tool_name.to_string());
        changed = true;
    }

    let before_always_ask = parsed.autonomy.always_ask.len();
    parsed.autonomy.always_ask.retain(|entry| entry != tool_name);
    if parsed.autonomy.always_ask.len() != before_always_ask {
        changed = true;
    }

    if changed {
        save_approval_lists(&contents, &config_path, &parsed).await?;
    }

    Ok(Some(config_path))
}

#[cfg(target_arch = "wasm32")]
pub async fn remove_non_cli_approval_from_config(
    _ctx: &ChannelRuntimeContext,
    _tool_name: &str,
) -> Result<Option<(PathBuf, bool)>> {
    Ok(None)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn remove_non_cli_approval_from_config(
    ctx: &ChannelRuntimeContext,
    tool_name: &str,
) -> Result<Option<(PathBuf, bool)>> {
    let Some(config_path) = runtime_config_path(ctx) else {
        return Ok(None);
    };

    let contents = tokio::fs::read_to_string(&config_path)
        .await
        .with_context(|| format!("Failed to read {}", config_path.display()))?;
    let mut parsed = parse_runtime_config(&contents, &config_path)?;

    let before_auto_approve = parsed.autonomy.auto_approve.len();
    parsed.autonomy.auto_approve.retain(|entry| entry != tool_name);
    let removed = parsed.autonomy.auto_approve.len() != before_auto_approve;

    if removed {
        save_approval_lists(&contents, &config_path, &parsed).await?;
    }

    Ok(Some((config_path, removed)))
}

pub async fn describe_non_cli_approvals(
    ctx: &ChannelRuntimeContext,
    sender: &str,
    channel: &str,
    reply_target: &str,
) -> Result<String> {
    let mut response = String::new();
    response.push_str("Supervised non-CLI tool approvals:\n");

    let mut runtime_auto =
        ctx.approval_manager.auto_approve_tools().into_iter().collect::<Vec<_>>();
    runtime_auto.sort();
    if runtime_auto.is_empty() {
        response.push_str("- Runtime auto_approve (effective): (none)\n");
    } else {
        let _ =
            writeln!(response, "- Runtime auto_approve (effective): {}", runtime_auto.join(", "));
    }

    let mut runtime_always =
        ctx.approval_manager.always_ask_tools().into_iter().collect::<Vec<_>>();
    runtime_always.sort();
    if runtime_always.is_empty() {
        response.push_str("- Runtime always_ask (effective): (none)\n");
    } else {
        let _ =
            writeln!(response, "- Runtime always_ask (effective): {}", runtime_always.join(", "));
    }

    let mut session_grants =
        ctx.approval_manager.non_cli_session_allowlist().into_iter().collect::<Vec<_>>();
    session_grants.sort();
    if session_grants.is_empty() {
        response.push_str("- Runtime session grants: (none)\n");
    } else {
        let _ = writeln!(response, "- Runtime session grants: {}", session_grants.join(", "));
    }

    let one_time_all_tools_tokens = ctx.approval_manager.non_cli_allow_all_once_remaining();
    let _ = writeln!(
        response,
        "- Runtime one-time all-tools bypass tokens: {}",
        one_time_all_tools_tokens
    );

    let mut pending_requests = ctx.approval_manager.list_non_cli_pending_requests(
        Some(sender),
        Some(channel),
        Some(reply_target),
    );
    pending_requests.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    if pending_requests.is_empty() {
        response.push_str("- Pending approvals (sender+chat/channel scoped): (none)\n");
    } else {
        response.push_str("- Pending approvals (sender+chat/channel scoped):\n");
        for req in pending_requests {
            let reason =
                req.reason.as_deref().filter(|text| !text.trim().is_empty()).unwrap_or("n/a");
            let _ = writeln!(
                response,
                "  - {}: tool={}, expires_at={}, reason={}",
                req.request_id,
                approval_target_label(&req.tool_name),
                req.expires_at,
                reason
            );
        }
    }

    let _ = writeln!(response, "- Unavailable channel tools: {}", NON_CLI_EXCLUDED_TOOLS.join(", "));

    let Some(config_path) = runtime_config_path(ctx) else {
        response.push_str(
            "- Persisted config approvals: unavailable (runtime config path not resolved)\n",
        );
        return Ok(response);
    };

    #[cfg(not(target_arch = "wasm32"))]
    {
        let contents = tokio::fs::read_to_string(&config_path)
            .await
            .with_context(|| format!("Failed to read {}", config_path.display()))?;
        let parsed = parse_runtime_config(&contents, &config_path)?;

        let mut auto_approve = parsed.autonomy.auto_approve;
        auto_approve.sort();
        if auto_approve.is_empty() {
            response.push_str("- Persisted autonomy.auto_approve: (none)\n");
        } else {
            let _ = writeln!(
                response,
                "- Persisted autonomy.auto_approve: {}",
                auto_approve.join(", ")
            );
        }

        let mut always_ask = parsed.autonomy.always_ask;
        always_ask.sort();
        if always_ask.is_empty() {
            response.push_str("- Persisted autonomy.always_ask: (none)\n");
        } else {
            let _ =
                writeln!(response, "- Persisted autonomy.always_ask: {}", always_ask.join(", "));
        }
    }

    #[cfg(target_arch = "wasm32")]
    {
        response.push_str("- Persisted config: unavailable on WASM\n");
    }

    let _ = writeln!(response, "- Config path: {}", config_path.display());
    Ok(response)
}

#[cfg(test)]
#[path = "approval_config_tests.rs"]
mod approval_config_tests;
