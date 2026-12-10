use super::profile::AcpLaunchProfile;
pub mod aionrs;
pub(super) mod antigravity;
pub mod amp_acp;
pub mod harn;
pub mod junie;
pub mod auggie;
pub mod autohand;
#[cfg(test)]
#[path = "autohand_tests.rs"]
mod autohand_tests;
pub mod claude;
pub mod codebuddy;
pub mod codex;
pub mod copilot;
pub mod corust;
pub mod cortex;
pub mod cursor;
pub mod dirac;
pub mod dimcode;
pub mod droid;
pub mod deepagents;
pub mod gemini;
pub mod glm_acp_agent;
pub mod goose;
pub mod grok;
pub mod mimo_code;
pub mod nova;
pub mod hermes;
pub mod iflow;
pub mod kilocode;
pub mod kimi;
pub mod kiro;
pub mod openclaw;
pub mod omp;
pub mod opencode;
pub mod pi;
pub mod poolside;
pub mod qoder;
pub mod qwen;
pub mod sigit;
pub mod snow;
pub mod stakpak;
pub mod trae;
pub mod vibe;
pub mod vtcode;

#[path = "linux/aionrs.rs"]
mod linux_aionrs;
#[path = "linux/auggie.rs"]
mod linux_auggie;
#[path = "linux/kilocode.rs"]
mod linux_kilocode;
#[path = "linux/autohand.rs"]
mod linux_autohand;

/// A per-adapter driver is registered only for targets covered by its release review.
pub(in crate::acp) struct LinuxDriver {
    /// ACP CLI wire protocol demonstrated by this release on the current target.
    pub protocol: model_protocols::ModelProtocol,
    /// Recheck target-specific artifact identity and the isolation used by this launch.
    /// The profile variant of the config also carries the host's launch reference.
    pub verify_host: fn(&agent_config::schema::AcpAgentConfig) -> anyhow::Result<()>,
    pub configure: fn(&mut AcpLaunchProfile, &str, &str) -> anyhow::Result<()>,
}

pub(in crate::acp) fn linux_driver(agent: &str) -> Option<LinuxDriver> {
    if !super::LINUX_GNU {
        return None;
    }
    match agent {
        "harn" => harn::linux_driver(),
        "aionrs" => linux_aionrs::driver(),
        "auggie" => linux_auggie::driver(),
        "autohand" => linux_autohand::driver(),
        "sigit" => sigit::linux_driver(),
        "kilocode" => linux_kilocode::driver(),
        "vtcode" => vtcode::linux_driver(),
        _ => None,
    }
}

impl LinuxDriver {
    pub(in crate::acp) fn verify(
        &self,
        agent: &str,
        config: &agent_config::schema::AcpAgentConfig,
    ) -> anyhow::Result<()> {
        #[cfg(target_os = "linux")]
        if agent == "auggie" {
            return acp_agent_registry::verify_auggie_linux_persistent_host_entry(
                &config.command,
                &config.args,
            )
            .map_err(anyhow::Error::msg);
        }
        let (command, args) = acp_agent_registry::reviewed_agent_command(agent)
            .map_err(anyhow::Error::msg)?
            .ok_or_else(|| anyhow::anyhow!("{agent}: no installed reviewed Linux entry"))?;
        self.verify_entry(agent, config, &command, &args)
    }

    fn available(&self, agent: &str) -> bool {
        let Ok(Some((command, args))) = acp_agent_registry::reviewed_agent_command(agent) else {
            return false;
        };
        let config = agent_config::schema::AcpAgentConfig {
            command, args, ..Default::default()
        };
        if agent == "aionrs" {
            // This configuration comes only from the registry result above,
            // never from request input. Actual launches still use verify_host.
            return linux_aionrs::verify_discovered_entry(&config).is_ok();
        }
        if agent == "auggie" {
            // Only this invocation's fully reviewed registry result reaches here.
            // Preview availability never replaces the launch/spawn integrity checks.
            return linux_auggie::verify_discovered_entry(&config).is_ok();
        }
        self.verify_entry(agent, &config, &config.command, &config.args).is_ok()
    }

    pub(in crate::acp) fn verify_entry(
        &self,
        agent: &str,
        config: &agent_config::schema::AcpAgentConfig,
        command: &str,
        args: &[String],
    ) -> anyhow::Result<()> {
        use std::path::Path;
        anyhow::ensure!(
            config.args.as_slice() == args
                && Path::new(command).is_absolute()
                && Path::new(&config.command).is_absolute()
                && Path::new(&config.command).canonicalize()? == Path::new(command).canonicalize()?,
            "{agent}: Linux launch differs from the reviewed entry"
        );
        (self.verify_host)(config)
    }
}

/// This advertises reviewed CLI binding support, not availability for every model.
/// Each selected model must pass launch_route before private configuration is written.
/// Only explicitly supported platforms are published for each route.
/// Patched adapters stay unavailable until their reviewed artifact is installed.
pub fn capabilities(
    agent: &str,
) -> Vec<vw_api_acp_model::acp_model_source::AcpModelSourceCapability> {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };
    #[cfg(windows)]
    let (cli_local, verified) = match acp_agent_registry::agent_registry::desktop_permission_agent(agent) {
        Some(backend) => {
            let (cli_local, session_model) = acp_agent_registry::windows_acp_model_sources(backend);
            (
                cli_local,
                session_model && verified_release(backend).is_some()
                    && (backend != "glm-acp-agent" || super::verify_glm_launch_arguments(&[]).is_ok()),
            )
        }
        // Custom keys retain explicit CLI-local configuration.
        None => (true, false),
    };
    #[cfg(not(windows))]
    let (cli_local, verified) = non_windows_model_sources(agent);
    let publish = |source, available| {
        if available {
            Capability::Supported { source }
        } else {
            Capability::Unsupported { source, reason: Reason::UnsupportedCli }
        }
    };
    vec![publish(Source::SessionModel, verified), publish(Source::CliLocal, cli_local)]
}

#[cfg(not(windows))]
fn non_windows_model_sources(agent: &str) -> (bool, bool) {
    if agent == "antigravity" {
        return (true, antigravity::available());
    }
    let patched = matches!(
        agent,
        "aionrs"
            | "nova"
            | "harn"
            | "mimo-code"
            | "omp"
            | "vtcode"
            | "junie"
            | "poolside"
            | "stakpak"
            | "deepagents"
            | "autohand"
            | "glm-acp-agent"
            | "amp-acp"
            | "sigit"
            | "auggie"
            | "trae"
            | "qoder"
            | "droid"
            | "corust-agent"
            | "cortex-code"
            | "cursor"
            | "codex"
            | "gemini"
            | "iflow"
            | "qwen"
            | "pi"
            | "goose"
            | "vibe"
            | "hermes"
    );
    let verified = if let Some(driver) = linux_driver(agent) {
        driver.available(agent)
    } else if agent == "glm-acp-agent" {
        super::validate_linux_session_model_target(agent).is_ok()
            && acp_agent_registry::reviewed_agent_command(agent).is_ok_and(|entry| {
                entry.is_some_and(|(_, args)| super::verify_glm_launch_arguments(&args).is_ok())
            })
    } else {
        // iFlow's explicit Linux managed requests retain their existing
        // reviewed entry. Public discovery awaits per-architecture evidence.
        cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && verified_release(agent).is_some()
            && (!patched
                || acp_agent_registry::reviewed_agent_command(agent)
                    .is_ok_and(|command| command.is_some()))
    };
    let cli_local = !(matches!(agent, "amp-acp" | "harn")
        || (agent == "aionrs" && cfg!(target_os = "linux"))
        || (agent == "sigit" && cfg!(target_os = "linux"))
        || (agent == "junie" && !super::LINUX_GNU)
        || (agent == "poolside" && verified));
    (cli_local, verified)
}

/// These are evidence bounds, never a compatibility claim for a newer release.
pub fn verified_release(agent: &str) -> Option<&'static str> {
    Some(match agent {
        "antigravity" if acp_agent_registry::ANTIGRAVITY_SESSION_MODEL_TARGET => "1.5.27",
        "claude" => {
            "0.26.0 (SDK 0.2.96 / Claude Code 2.1.96); 0.31.0 (SDK 0.2.119 / Claude Code 2.1.119)"
        }
        "auggie" => "0.37.1",
        "autohand" => "0.9.11 (46a28b16)",
        "deepagents" => "0.1.42 (reviewed host boundary)",
        "dimcode" => "0.5.28",
        "qoder" => "1.1.88",
        "trae" => "0.121.3",
        "corust-agent" => "0.6.0",
        "cortex-code" => "1.2.46",
        "cursor" => "2026.11.11-b912975",
        "droid" => "1.9.0",
        "codex" => "2.13.0 (Codex 0.175.0)",
        "gemini" => "0.66.0",
        "iflow" => "0.5.19",
        "qwen" => "0.26.7",
        "pi" => "0.0.22 (Pi 0.73.1)",
        "goose" => "1.57.0",
        "vibe" => "3.0.4",
        "hermes" => "0.19.0",
        "codebuddy" => "2.179.3",
        "glm-acp-agent" => "1.17.1",
        "grok" => "1.0.24; 1.0.77",
        "nova" => "1.1.65 (reviewed host model binding)",
        "amp-acp" => "0.12.0 (Amp 0.0.1778732631-gc5875c; reviewed local ThreadWorker)",
        "sigit" => "1.7.10 (reviewed host boundary)",
        "dirac" => "0.5.24",
        "aionrs" => "0.2.11",
        "harn" => "0.10.201",
        "mimo-code" => "0.1.17",
        "omp" => "18.22.0",
        "vtcode" => "0.183.0",
        "junie" => "26.11.2 (4100.5)",
        "poolside" => "1.0.16",
        "stakpak" => "0.3.88",
        "snow" => "0.9.14",
        "copilot" => "1.0.105",
        "kilocode" => "7.8.18",
        "kimi" => "2.5.0",
        "kiro" => "3.0.0",
        "opencode" => "1.19.5",
        "openclaw" => "2026.10.10",
        _ => return None,
    })
}

/// The source is the reviewed CLI's actual wire format, never the upstream target.
pub fn source_protocol(
    agent: &str,
    api: &model_types::ApiInfo,
) -> anyhow::Result<model_protocols::ModelProtocol> {
    use model_protocols::ModelProtocol as P;
    if let Some(driver) = linux_driver(agent) {
        return Ok(driver.protocol);
    }
    Ok(match agent {
        "nova" | "amp-acp" | "claude" => P::Messages,
        "codex" | "kiro" => P::Responses,
        "gemini" | "antigravity" => P::Gemini,
        "corust-agent" | "cortex-code" | "aionrs" | "omp" | "mimo-code" | "junie" | "harn" | "vtcode" | "poolside" | "stakpak" | "grok" | "dimcode" | "deepagents" | "autohand" | "sigit" | "glm-acp-agent" | "dirac" | "auggie" | "cursor" | "droid"
        | "codebuddy" | "goose" | "hermes" | "iflow" | "kilocode" | "openclaw" | "qoder"
        | "qwen" | "trae" => P::Chat,
        "opencode" => model_transport::routing_selection::client_protocol(api)
            .map_err(|_| anyhow::anyhow!("ACP selected model has no executable HTTP contract"))?,
        "snow" | "kimi" => model_transport::routing_selection::configured_api_protocol(api)
            .map_err(|_| anyhow::anyhow!("ACP selected model protocol is unsupported"))?,
        "copilot" => copilot::source_protocol(api)?,
        "pi" => pi::source_protocol(api),
        "vibe" => vibe::source_protocol(api)?,
        _ => anyhow::bail!("ACP session_model driver is not verified"),
    })
}

/// Startup uses the same deployment/authentication selector as the relay. Dynamic
/// payload capabilities are checked again when each actual request is dispatched.
pub fn launch_route(
    agent: &str,
    profile: &AcpLaunchProfile,
) -> anyhow::Result<provider_protocol_routes::ProtocolRoute> {
    use provider_protocol_routes::RouteCapability as C;
    let api = profile
        .model_api
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("ACP requires selected model transport metadata"))?;
    if cfg!(target_os = "linux") && agent == "harn" {
        anyhow::ensure!(model_transport::routing_selection::configured_api_protocol(api)
            .map_err(anyhow::Error::msg)? == model_protocols::ModelProtocol::Chat,
            "Harn Linux read-only binding requires a native Chat upstream");
    }
    let source = source_protocol(agent, api)?;
    let required = [C::Text, C::Streaming, C::Tools];
    let available = if profile.model_supports_tool_call { &required[..] } else { &required[..2] };
    let conversions = model_transport::routing_selection::relay_conversions(agent == "codex");
    model_transport::routing_selection::select_api(
        api,
        &profile.binding.identity().provider,
        source,
        &required,
        available,
        &conversions,
        model_transport::routing_selection::Execution::Relay,
    )
    .map_err(anyhow::Error::from)
}

pub fn configure(
    agent: &str,
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    directory: &str,
) -> anyhow::Result<()> {
    #[cfg(windows)]
    let agent = acp_agent_registry::agent_registry::desktop_permission_agent(agent).unwrap_or(agent);
    #[cfg(windows)]
    if agent != "antigravity" {
        // Antigravity checks the generated request reference in its own driver.
        super::verify_session_model_config(agent, profile.config())?;
    }
    let route = launch_route(agent, profile)?;
    if let Some(driver) = linux_driver(agent) {
        driver.verify(agent, profile.config())?;
        #[cfg(target_os = "linux")]
        if agent == "auggie" {
            // Same profile, immediately after the complete check above; no await
            // or caller-supplied replacement can intervene before configuration.
            return auggie::configure_linux_verified(profile, endpoint, directory);
        }
        return (driver.configure)(profile, endpoint, directory);
    }
    match agent {
        "antigravity" => antigravity::configure(profile, endpoint),
        "aionrs" => aionrs::configure(profile, endpoint, directory),
        "amp-acp" => amp_acp::configure(profile, endpoint),
        "junie" => junie::configure(profile, endpoint, directory),
        "harn" => harn::configure(profile, endpoint, directory),
        "mimo-code" => mimo_code::configure(profile, endpoint, directory),
        "omp" => omp::configure(profile, endpoint, directory),
        "vtcode" => vtcode::configure(profile, endpoint, directory),
        "poolside" => poolside::configure(profile, endpoint),
        "stakpak" => stakpak::configure(profile, endpoint, directory),
        "auggie" => auggie::configure(profile, endpoint),
        "autohand" => autohand::configure(
            profile,
            endpoint,
            cfg!(all(target_os = "macos", target_arch = "aarch64"))
                && profile.model_has_connection
                && model_transport::routing_selection::is_openai_chat_token_sharing_bridge(&route),
        ),
        "deepagents" => deepagents::configure(profile, endpoint, directory),
        "dimcode" => dimcode::configure(profile, endpoint, directory),
        "claude" => claude::configure(profile, endpoint),
        "codex" => codex::configure(profile, endpoint),
        "codebuddy" => codebuddy::configure(profile, endpoint),
        "goose" => goose::configure(profile, endpoint),
        "vibe" => vibe::configure(profile, endpoint),
        "hermes" => hermes::configure(profile, endpoint),
        "snow" => snow::configure(profile, endpoint),
        "copilot" => copilot::configure(profile, endpoint, directory),
        "corust-agent" => corust::configure(profile, endpoint, directory),
        "cortex-code" => cortex::configure(profile, endpoint, directory),
        "cursor" => cursor::configure(profile, endpoint),
        "droid" => droid::configure(profile, endpoint),
        "glm-acp-agent" => glm_acp_agent::configure(profile, endpoint),
        "grok" => grok::configure(profile, endpoint),
        "nova" => nova::configure(profile, endpoint),
        "sigit" => sigit::configure(profile, endpoint),
        "dirac" => dirac::configure(profile, endpoint),
        "gemini" => gemini::configure(profile, endpoint),
        "iflow" => {
            let subscription = profile.model_has_connection
                && model_transport::routing_selection::is_openai_chat_token_sharing_bridge(&route);
            iflow::configure(profile, endpoint, subscription)
        }
        "kilocode" => kilocode::configure(profile, endpoint),
        "kimi" => kimi::configure(profile, endpoint),
        "kiro" => kiro::configure(profile, endpoint),
        "opencode" => opencode::configure(profile, endpoint),
        "openclaw" => openclaw::configure(profile, endpoint, directory),
        "pi" => pi::configure(profile, endpoint),
        "qoder" => qoder::configure(profile, endpoint),
        "qwen" => qwen::configure(profile, endpoint),
        "trae" => trae::configure(profile, endpoint, &route),
        _ => anyhow::bail!("unknown ACP model-source driver"),
    }
}

#[cfg(test)]
#[path = "deepagents_tests.rs"]
mod deepagents_tests;

#[cfg(test)]
#[path = "dimcode_tests.rs"]
mod dimcode_tests;

#[cfg(test)]
#[path = "nova_tests.rs"]
mod nova_tests;

#[cfg(test)]
#[path = "harn_tests.rs"]
mod harn_tests;

#[cfg(all(test, unix))]
mod mimo_code_tests;

#[cfg(test)]
#[path = "omp_tests.rs"]
mod omp_tests;

#[cfg(windows)]
pub(super) fn validate_grok_windows_launch(config: &agent_config::schema::AcpAgentConfig) -> anyhow::Result<()> {
    grok::windows::validate_launch(config)
}

#[cfg(windows)]
pub(in crate::acp) fn verify_grok_windows_python(command: &str) -> anyhow::Result<()> {
    grok::windows::verify_python_entry(command)
}
