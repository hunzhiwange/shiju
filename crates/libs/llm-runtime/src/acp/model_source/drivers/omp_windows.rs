//! Bind ordinary ACP scheduling to the reviewed, offline Windows model pipe.
use super::super::super::profile::{AcpLaunchProfile, REFERENCE_ENV};
use std::sync::Arc;

pub fn bind_windows_omp_session(
    profile: &mut AcpLaunchProfile,
    backend: Arc<dyn model_relay_http::RelayBackend>,
    host: Arc<dyn model_relay_http::RelayHost>,
) -> anyhow::Result<()> {
    validate(profile)?;
    let config = profile.config().clone();
    let reference = config.env[REFERENCE_ENV].clone();
    let binding = profile.binding.clone();
    let configuration = configuration(profile)?;
    profile.session_model_id = Some(format!("shiju-session/{}", profile.model_alias));
    profile.omp_windows_session = Some(acp_client::OmpWindowsSession::new(
        reference,
        Arc::new(move |io, started, revoked| {
            Box::pin(run(
                config.clone(),
                configuration.clone(),
                binding.clone(),
                backend.clone(),
                host.clone(),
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
    io: tokio::io::DuplexStream,
    started: tokio::sync::oneshot::Sender<u32>,
    revoked: tokio::sync::oneshot::Receiver<()>,
) -> std::io::Result<()> {
    let result = async {
        // Repeat identity validation at the last point before LPAC.
        let executable = acp_agent_registry::verify_windows_acp_launch(
            "omp",
            &config.command,
            &config.args,
            true,
        )
        .map_err(std::io::Error::other)?;
        let relay = Arc::new(tokio::sync::Mutex::new(
            model_relay_http::StakpakStdioRelay::new_omp(binding.clone(), backend, host)
                .map_err(|_| std::io::Error::other("Omp model binding rejected"))?,
        ));
        let token = binding.cancelled();
        let revoked = async {
            tokio::select! { biased; _ = token.cancelled() => {}, _ = revoked => {} }
        };
        let (input, output) = tokio::io::split(io);
        let outcome = acp_host_io::isolated_stdio::run_omp_session_with_started(
            &executable,
            input,
            output,
            |payload| {
                let relay = relay.clone();
                async move { relay.lock().await.request(payload).await.map_err(|_| ()) }
            },
            configuration,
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
    anyhow::ensure!(!profile.model_alias.is_empty(), "OMP requires a selected model");
    Ok(serde_json::json!({
        "model": profile.model_alias,
        "contextWindow": profile.model_context_limit.max(1),
        "maxTokens": profile.model_output_limit.max(1),
    }))
}

fn validate(profile: &AcpLaunchProfile) -> anyhow::Result<()> {
    anyhow::ensure!(
        profile.config().args == ["acp"]
            && profile.config().env.len() == 1
            && profile.config().env.get(REFERENCE_ENV)
                == Some(&super::super::super::profile::launch_reference(profile.binding.identity())?)
            && profile.binding.identity().session.ends_with(":omp")
            && profile.model_supports_tool_call
            && profile.managed_mcp.is_none(),
        "Invalid Windows Omp model-only launch"
    );
    // Official stock binaries on both architectures remain rejected by production
    // contracts. Only a pinned, reviewed session-model artifact may reach LPAC.
    acp_agent_registry::verify_windows_acp_launch(
        "omp",
        &profile.config().command,
        &profile.config().args,
        true,
    )
    .map_err(anyhow::Error::msg)?;
    Ok(())
}

#[cfg(test)]
#[path = "omp_windows_binding_tests.rs"]
mod tests;
