//! Request-owned ACP CLI launch configuration.
pub mod profile;
pub mod gateway;
#[cfg(windows)]
mod stakpak_windows;
#[cfg(windows)]
mod mimo_windows;
#[cfg(windows)]
pub use mimo_windows::bind_windows_mimo_session;
#[cfg(windows)]
pub use stakpak_windows::bind_windows_stakpak_session;
pub mod drivers;
#[cfg(windows)]
mod windows_private_dir;

pub(super) const LINUX_GNU: bool = cfg!(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
));

/// Process-keyed one-way digest: cache diagnostics cannot disclose or guess credentials.
pub fn fingerprint(bytes: &[u8]) -> String {
    static KEY: std::sync::LazyLock<ring::hmac::Key> = std::sync::LazyLock::new(|| {
        let mut key = [0; 32];
        getrandom::fill(&mut key).expect("ACP cache fingerprint entropy unavailable");
        ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &key)
    });
    hex::encode(ring::hmac::sign(&KEY, bytes).as_ref())
}

pub fn launch_identity(
    tenant: vw_api_transport::TenantScope,
    project: String,
    agent: &str,
    model: &model_types::Model,
    session: &str,
) -> model_transport::RelayIdentity {
    model_transport::RelayIdentity {
        tenant,
        project,
        session: format!("{session}:{agent}"),
        provider: model.provider_id.clone(),
        model: model.id.clone(),
        generation: 0,
    }
}

fn verify_glm_launch_host() -> anyhow::Result<()> {
    anyhow::ensure!(
        cfg!(any(target_os = "linux", target_os = "macos", target_os = "windows")),
        "GLM managed launch is unavailable on this platform"
    );
    #[cfg(windows)]
    anyhow::ensure!(
        std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .is_some_and(|path| path.is_absolute() && path.is_dir()),
        "GLM managed launch requires a Windows local application data directory"
    );
    // Match the ACP client's Node resolution for the reviewed JavaScript entry.
    #[cfg(windows)]
    acp_agent_registry::reviewed_windows_glm_node().map_err(anyhow::Error::msg)?;
    #[cfg(not(windows))]
    anyhow::ensure!(
        shell_command::resolve_executable("node").is_some_and(|path| path.is_absolute()),
        "Managed GLM requires Node.js"
    );
    Ok(())
}

pub(super) fn validate_linux_session_model_target(agent: &str) -> anyhow::Result<()> {
    if cfg!(target_os = "linux") {
        // The Linux driver must discover the installed, reviewed model entry.
        anyhow::ensure!(
            (LINUX_GNU && matches!(agent, "glm-acp-agent" | "iflow"))
                || (agent == "antigravity" && acp_agent_registry::ANTIGRAVITY_SESSION_MODEL_TARGET)
                || drivers::linux_driver(agent).is_some(),
            "{agent}: no verified Linux session_model launch"
        );
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn verify_session_model_launch(
    agent: &str,
    command: &str,
    args: &[String],
) -> anyhow::Result<()> {
    verify_session_model_config(agent, &agent_config::schema::AcpAgentConfig {
        command: command.into(),
        args: args.to_vec(),
        ..Default::default()
    })
}

pub(super) fn verify_session_model_config(
    agent: &str,
    config: &agent_config::schema::AcpAgentConfig,
) -> anyhow::Result<()> {
    verify_session_model_config_for_connection(agent, config, false)
}

/// Stakpak's Windows bridge forwards one ACP prompt through the existing
/// authorized Chat handler. The pipe carries neither the relay token nor a URL.
#[cfg(windows)]
pub async fn run_windows_stakpak_model_session(
    config: &agent_config::schema::AcpAgentConfig,
    binding: std::sync::Arc<model_transport::RelayBinding>,
    backend: std::sync::Arc<dyn model_relay_http::RelayBackend>,
    host: std::sync::Arc<dyn model_relay_http::RelayHost>,
    acp_io: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
) -> anyhow::Result<()> {
    let executable = acp_agent_registry::verify_windows_acp_launch(
        "stakpak", &config.command, &config.args, true,
    ).map_err(anyhow::Error::msg)?;
    anyhow::ensure!(config.args == ["acp"], "invalid Windows Stakpak bridge arguments");
    let reference = profile::launch_reference(binding.identity())?;
    anyhow::ensure!(
        config.env.get(profile::REFERENCE_ENV) == Some(&reference),
        "Windows Stakpak bridge is not bound to this model request"
    );
    let relay = std::sync::Arc::new(tokio::sync::Mutex::new(
        model_relay_http::StakpakStdioRelay::new(binding.clone(), backend, host)?,
    ));
    let (input, output) = tokio::io::split(acp_io);
    let result = acp_host_io::stakpak_windows::run(
        &executable, input, output,
        |payload| {
            let relay = relay.clone();
            async move { relay.lock().await.request(payload).await.map_err(|_| ()) }
        },
        binding.cancelled().cancelled(),
    ).await;
    relay.lock().await.cancel();
    result.map_err(Into::into)
}

fn verify_session_model_config_for_connection(
    agent: &str,
    config: &agent_config::schema::AcpAgentConfig,
    bound: bool,
) -> anyhow::Result<()> {
    if agent == "antigravity" {
        return drivers::antigravity::verify_config(config).map(|_| ());
    }
    validate_linux_session_model_target(agent)?;
    if let Some(driver) = drivers::linux_driver(agent) {
        return driver.verify(agent, config);
    }
    #[cfg(windows)]
    {
        let _ = bound;
        let backend = acp_agent_registry::agent_registry::desktop_permission_agent(agent).unwrap_or(agent);
        if backend == "glm-acp-agent" {
            verify_glm_launch_arguments(&config.args)?;
        }
        acp_agent_registry::verify_windows_acp_launch(backend, &config.command, &config.args, true)
            .map_err(anyhow::Error::msg)?;
        anyhow::ensure!(drivers::verified_release(backend).is_some(), "Unknown ACP model-source driver");
        return Ok(());
    }
    #[cfg(not(windows))]
    verify_non_windows_session_model_launch(agent, &config.command, &config.args, bound)
}

#[cfg(not(windows))]
fn verify_non_windows_session_model_launch(
    agent: &str, command: &str, args: &[String], bound: bool,
) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    if bound {
        acp_agent_registry::verify_bound_model_executable(agent, command)
            .map_err(anyhow::Error::msg)?;
    }
    // Claude verifies its native engine when spawning. DimCode and Dirac
    // retain their original launchers when the session has no MCP mount.
    if !(cfg!(target_os = "macos") && bound) && !matches!(agent, "claude" | "dimcode" | "dirac") {
        acp_agent_registry::verify_reviewed_agent_executable(agent, command)
            .map_err(anyhow::Error::msg)?;
    }
    match agent {
        "glm-acp-agent" => verify_glm_launch_arguments(args)?,
        "iflow" if LINUX_GNU => {
            anyhow::ensure!(
                args == ["--experimental-acp"],
                "iFlow managed model requires the pinned ACP argument list"
            );
        }
        _ => {}
    }
    Ok(())
}

fn verify_glm_launch_arguments(args: &[String]) -> anyhow::Result<()> {
    verify_glm_launch_host()?;
    anyhow::ensure!(args.is_empty(), "Unsupported managed GLM launch arguments");
    Ok(())
}

/// Apply launch policy to the freshly resolved catalog model and host-owned identity.
pub fn prepare_profile(agent: &str, config: &agent_config::schema::AcpAgentConfig, resolved: &model_types::Model, identity: model_transport::RelayIdentity, state_root: impl FnOnce() -> std::path::PathBuf) -> anyhow::Result<profile::AcpLaunchProfile> {
    use std::borrow::Cow;

    anyhow::ensure!(
        resolved.status == "active" && !crate::prompt::is_acp_model(resolved),
        "ACP launch requires an active non-ACP model"
    );
    // Selection previews and real turns must resolve the same reviewed Auggie
    // native wrapper to its host Node before checking the bound environment.
    #[cfg(target_os = "linux")]
    let reviewed_auggie = if agent == "auggie" {
        Some(drivers::auggie::managed_entry(config)?)
    } else { None };
    #[cfg(target_os = "linux")]
    let config = reviewed_auggie.as_ref().unwrap_or(config);
    let bound = resolved.connection().is_some();
    let bound_config = bound.then(|| connection_launch_config(agent, config)).transpose()?;
    let config = bound_config.as_deref().unwrap_or(config);
    let config = if agent == "antigravity" {
        let command = drivers::antigravity::verify_config(config)?;
        Cow::Owned(agent_config::schema::AcpAgentConfig { command, ..config.clone() })
    } else {
        match verify_session_model_config_for_connection(agent, config, bound) {
            Ok(()) => Cow::Borrowed(config),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            Err(error) if agent == "copilot" => {
                let command = acp_agent_registry::agent_registry::reviewed_macos_copilot_session_command(
                    &config.command,
                    &config.args,
                )
                .map_err(anyhow::Error::msg)?
                .ok_or(error)?;
                let config = agent_config::schema::AcpAgentConfig { command, ..config.clone() };
                verify_session_model_config_for_connection(agent, &config, bound)?;
                Cow::Owned(config)
            }
            Err(error) => return Err(error),
        }
    };
    let mut profile = profile::AcpLaunchProfile::new_for_agent(agent, &config, identity)?;
    profile.apply_model(resolved);
    if LINUX_GNU {
        drivers::launch_route(agent, &profile)?;
    }
    profile.bind_state_root(agent, state_root())?;
    Ok(profile)
}

fn connection_launch_config<'a>(
    agent: &str,
    config: &'a agent_config::schema::AcpAgentConfig,
) -> anyhow::Result<std::borrow::Cow<'a, agent_config::schema::AcpAgentConfig>> {
    use std::borrow::Cow;

    // The reviewed VT Code sandbox supplies ACP activation through the Linux
    // read-only TOML or the macOS launcher.
    let config = if (LINUX_GNU || cfg!(all(target_os = "macos", target_arch = "aarch64")))
        && agent == "vtcode"
        && config.args == ["acp"]
        && config.env.len() == 2
        && ["VT_ACP_ENABLED", "VT_ACP_ZED_ENABLED"]
            .iter()
            .all(|key| config.env.get(*key).is_some_and(|value| value == "1"))
    {
        Cow::Owned(agent_config::schema::AcpAgentConfig {
            command: config.command.clone(),
            args: config.args.clone(),
            env: Default::default(),
        })
    } else {
        Cow::Borrowed(config)
    };
    validate_connection_environment(agent, &config)?;
    Ok(config)
}

pub(crate) fn validate_connection_environment(
    agent: &str,
    config: &agent_config::schema::AcpAgentConfig,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        config.env.iter().all(|(key, value)| {
            matches!((agent, key.as_str()),
                ("copilot", drivers::copilot::PROJECT_SKILLS_ENV)
                    | ("openclaw", drivers::openclaw::RESTRICTED_ENV | "SHIJU_OPENCLAW_SKILL_ROOT")
            ) || cfg!(all(target_os = "macos", target_arch = "aarch64"))
                && agent == "auggie"
                && key == "AUGMENT_DISABLE_AUTO_UPDATE"
                && value == "1"
        }),
        "Bound ACP launches require a gateway-owned model environment"
    );
    Ok(())
}

/// Finish the reviewed driver configuration after the host binds its actual relay.
pub async fn configure_profile(
    agent: &str,
    profile: &mut profile::AcpLaunchProfile,
    endpoint: &str,
    directory: &str,
    openclaw_mcp: &serde_json::Map<String, serde_json::Value>,
) -> anyhow::Result<()> {
    if agent == "openclaw" && !openclaw_mcp.is_empty() {
        #[cfg(windows)]
        verify_session_model_config(agent, profile.config())?;
        drivers::launch_route(agent, profile)?;
        drivers::openclaw::configure_with_mcp(profile, endpoint, directory, openclaw_mcp)?;
    } else {
        drivers::configure(agent, profile, endpoint, directory)?;
    }
    if let Some(gateway) = profile.gateway.as_mut() { gateway.start().await?; }
    Ok(())
}

#[cfg(test)]
mod glm_capability_tests;
