//! Bind ordinary ACP scheduling to the reviewed, offline Windows model pipe.
use super::{profile::AcpLaunchProfile, profile::REFERENCE_ENV};
use std::sync::Arc;

pub fn bind_windows_stakpak_session(
    profile: &mut AcpLaunchProfile,
    backend: Arc<dyn model_relay_http::RelayBackend>,
    host: Arc<dyn model_relay_http::RelayHost>,
) -> anyhow::Result<()> {
    validate(profile)?;
    let config = profile.config().clone();
    let reference = config.env[REFERENCE_ENV].clone();
    let binding = profile.binding.clone();
    profile.session_model_id = Some(binding.identity().model.clone());
    profile.stakpak_windows_session = Some(acp_client::StakpakWindowsSession::new(
        reference,
        Arc::new(move |io, started, revoked| {
            Box::pin(run(
                config.clone(),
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
            "stakpak",
            &config.command,
            &config.args,
            true,
        )
        .map_err(std::io::Error::other)?;
        let relay = Arc::new(tokio::sync::Mutex::new(
            model_relay_http::StakpakStdioRelay::new(binding.clone(), backend, host)
                .map_err(|_| std::io::Error::other("Stakpak model binding rejected"))?,
        ));
        let token = binding.cancelled();
        let revoked = async {
            tokio::select! { biased; _ = token.cancelled() => {}, _ = revoked => {} }
        };
        let (input, output) = tokio::io::split(io);
        let outcome = acp_host_io::isolated_stdio::run_stakpak_session_with_started(
            &executable,
            input,
            output,
            |payload| {
                let relay = relay.clone();
                let binding = binding.clone();
                async move {
                    if payload == serde_json::json!({"op":"describe"}) {
                        return describe_model(&binding);
                    }
                    relay.lock().await.request(payload).await.map_err(|_| ())
                }
            },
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

fn describe_model(binding: &model_transport::RelayBinding) -> Result<serde_json::Value, ()> {
    if !binding.identity().session.ends_with(":stakpak")
        || !binding.accepts(binding.bearer_token(), binding.identity())
        || binding.identity().model.is_empty()
    {
        return Err(());
    }
    Ok(
        serde_json::json!({"model":binding.identity().model,"protocol":"chat","tools":false,"mcp":false,"skills":false}),
    )
}

fn validate(profile: &AcpLaunchProfile) -> anyhow::Result<()> {
    anyhow::ensure!(
        profile.config().args == ["acp"]
            && profile.config().env.len() == 1
            && profile.config().env.get(REFERENCE_ENV)
                == Some(&super::profile::launch_reference(profile.binding.identity())?)
            && profile.binding.identity().session.ends_with(":stakpak")
            && profile.model_supports_tool_call
            && profile.managed_mcp.is_none(),
        "Invalid Windows Stakpak model-only launch"
    );
    // Official stock x64 and pending ARM64 remain rejected by their production
    // contracts. Only a pinned, reviewed session-model artifact may reach LPAC.
    acp_agent_registry::verify_windows_acp_launch(
        "stakpak",
        &profile.config().command,
        &profile.config().args,
        true,
    )
    .map_err(anyhow::Error::msg)?;
    Ok(())
}

#[cfg(test)]
#[path = "stakpak_windows_binding_tests.rs"]
mod tests;
