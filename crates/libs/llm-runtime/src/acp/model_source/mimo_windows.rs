//! Bind ordinary ACP scheduling to the reviewed, offline Windows model pipe.
use super::{profile::AcpLaunchProfile, profile::REFERENCE_ENV};
use std::sync::Arc;
use acp_host_io::isolated_stdio::MimoToolChannel;

pub fn bind_windows_mimo_session(
    profile: &mut AcpLaunchProfile,
    backend: Arc<dyn model_relay_http::RelayBackend>,
    host: Arc<dyn model_relay_http::RelayHost>,
    tools: Option<MimoToolChannel>,
) -> anyhow::Result<()> {
    validate(profile)?;
    anyhow::ensure!(
        tools.is_some() == profile.managed_mcp.is_some()
            && profile.managed_mcp.as_ref().is_none_or(|(servers, _)| servers.is_empty())
            && (tools.is_none() || profile.managed_mcp_current.is_some()),
        "Windows MiMo requires private, reviewed tool bindings"
    );
    let config = profile.config().clone();
    let reference = config.env[REFERENCE_ENV].clone();
    let binding = profile.binding.clone();
    let configuration = configuration(profile)?;
    profile.mimo_windows_session = Some(acp_client::MimoWindowsSession::new(
        reference,
        Arc::new(move |io, started, revoked| {
            Box::pin(run(
                config.clone(),
                configuration.clone(),
                binding.clone(),
                backend.clone(),
                host.clone(),
                tools.clone(),
                io,
                started,
                revoked,
            ))
        }),
    ));
    Ok(())
}

async fn run(
    config: agent_config::schema::AcpAgentConfig,
    configuration: serde_json::Value,
    binding: Arc<model_transport::RelayBinding>,
    backend: Arc<dyn model_relay_http::RelayBackend>,
    host: Arc<dyn model_relay_http::RelayHost>,
    tools: Option<MimoToolChannel>,
    io: tokio::io::DuplexStream,
    started: tokio::sync::oneshot::Sender<u32>,
    revoked: tokio::sync::oneshot::Receiver<()>,
) -> std::io::Result<()> {
    let result = async {
        // Repeat identity validation at the last point before LPAC.
        let executable = acp_agent_registry::verify_windows_acp_launch(
            "mimo-code",
            &config.command,
            &config.args,
            true,
        )
        .map_err(std::io::Error::other)?;
        let relay = Arc::new(tokio::sync::Mutex::new(
            model_relay_http::StakpakStdioRelay::new_mimo(binding.clone(), backend, host)
                .map_err(|_| std::io::Error::other("Mimo model binding rejected"))?,
        ));
        let token = binding.cancelled();
        let revoked = async {
            tokio::select! { biased; _ = token.cancelled() => {}, _ = revoked => {} }
        };
        let (input, output) = tokio::io::split(io);
        let outcome = acp_host_io::isolated_stdio::run_mimo_session_with_started(
            &executable,
            input,
            output,
            |payload| {
                let relay = relay.clone();
                async move { relay.lock().await.request(payload).await.map_err(|_| ()) }
            },
            configuration,
            tools,
            revoked,
            move |pid| {
                let _ = started.send(pid);
            },
        )
        .await;
        relay.lock().await.cancel();
        outcome
    }
    .await;
    // Completion and startup failure both retire this prompt's binding.
    binding.revoke();
    result
}

fn configuration(profile: &AcpLaunchProfile) -> anyhow::Result<serde_json::Value> {
    anyhow::ensure!(!profile.model_alias.is_empty(), "MiMo requires a selected model");
    let model = format!("shiju-session/{}", profile.model_alias);
    Ok(serde_json::json!({
        "model": model, "small_model": model,
        "enabled_providers": ["shiju-session"],
        "provider": {"shiju-session": {
            "npm": "@ai-sdk/openai-compatible",
            "only_configured_models": true,
            "options": {"baseURL": "http://shiju.mimo.invalid/v1", "apiKey": "private-handle"},
            "models": {(profile.model_alias.clone()): {
                "name": "Session model", "tool_call": true,
                "limit": {"context": profile.model_context_limit.max(1),
                          "output": profile.model_output_limit.max(1)}
            }}
        }},
        "permission": {"*": "deny"},
        "agent": {"build": {"tool_allowlist": []}, "plan": {"tool_allowlist": []}},
        "mcp": {}, "autoupdate": false, "share": "disabled"
    }))
}

fn validate(profile: &AcpLaunchProfile) -> anyhow::Result<()> {
    anyhow::ensure!(
        profile.config().args == ["acp", "--pure"]
            && profile.config().env.len() == 1
            && profile.config().env.get(REFERENCE_ENV)
                == Some(&super::profile::launch_reference(profile.binding.identity())?)
            && profile.binding.identity().session.ends_with(":mimo-code")
            && profile.model_supports_tool_call,
        "Invalid Windows Mimo model-only launch"
    );
    // Official stock binaries on both architectures remain rejected by production
    // contracts. Only a pinned, reviewed session-model artifact may reach LPAC.
    acp_agent_registry::verify_windows_acp_launch(
        "mimo-code",
        &profile.config().command,
        &profile.config().args,
        true,
    )
    .map_err(anyhow::Error::msg)?;
    Ok(())
}

#[cfg(test)]
#[path = "mimo_windows_binding_tests.rs"]
mod tests;
