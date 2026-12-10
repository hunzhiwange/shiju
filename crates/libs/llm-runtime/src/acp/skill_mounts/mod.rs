//! Explicit supplier gates. Unverified directory contracts must fail closed.
use super::{Error, acp_option_error};
pub(super) mod aionrs;
pub(super) mod amp_acp;
pub(super) mod harn;
pub(super) mod auggie;
pub(super) mod autohand;
mod claude;
mod codebuddy;
mod codex;
mod copilot;
pub(super) mod cortex_code;
pub(super) mod corust_agent;
mod cursor;
pub(super) mod dimcode;
mod dirac;
pub(super) mod droid;
#[cfg(test)]
mod deepagents_tests;
mod gemini;
pub(super) mod antigravity;
pub(super) mod glm_acp_agent;
mod goose;
mod grok;
pub(super) mod hermes;
mod iflow;
pub(super) mod junie;
pub(super) mod kilocode;
mod kimi;
mod kiro;
pub(super) mod mimo_code;
mod nova;
pub(super) mod omp;
pub(super) mod openclaw;
pub(super) mod opencode;
pub(super) mod pi;
pub(super) mod poolside;
pub(super) mod qoder;
mod qwen;
pub(super) mod sigit;
mod snow;
pub(super) mod stakpak;
pub(super) mod trae;
mod vibe;
pub(super) mod vtcode;

#[path = "linux/aionrs.rs"]
mod linux_aionrs;
#[path = "linux/auggie.rs"]
mod linux_auggie;
#[path = "linux/autohand.rs"]
mod linux_autohand;

use super::{host::HostFuture, model_source::profile::AcpLaunchProfile};
use std::path::Path;

type PublishLinuxSkills = fn(&mut AcpLaunchProfile, &Path, &Path) -> Result<(), Error>;
type PrepareLinuxMcp = for<'a> fn(
    &'a mut AcpLaunchProfile,
    &'a Path,
    &'a [agent_client_protocol::McpServer],
) -> HostFuture<'a, anyhow::Result<()>>;

#[derive(Clone, Copy)]
pub(super) enum LinuxMcpLaunch {
    Adapter(PrepareLinuxMcp),
    /// The driver consumes the gateway's approval configuration before spawning.
    AuggieGateway,
    /// Request-owned Unix MCP listener with its own bearer for the siGit candidate.
    SigitGateway,
    /// Native exec-locked graph worker, reviewed and revoked by the host.
    AionrsBroker,
}

#[derive(Default)]
pub(super) struct LinuxMounts {
    /// Publish a read-only view of the verified skill lease into the isolated launch.
    pub(super) skills: Option<PublishLinuxSkills>,
    /// Review and project the selected servers with call-ID approvals and a revocable lease.
    pub(super) mcp: Option<LinuxMcpLaunch>,
}

pub fn auggie_linux_gateway_mcp() -> bool {
    matches!(linux_mounts("auggie").mcp, Some(LinuxMcpLaunch::AuggieGateway))
}

pub fn sigit_linux_gateway_mcp() -> bool {
    matches!(linux_mounts("sigit").mcp, Some(LinuxMcpLaunch::SigitGateway))
}

pub(super) fn linux_mounts(agent: &str) -> LinuxMounts {
    if super::model_source::drivers::linux_driver(agent).is_none() {
        return LinuxMounts::default();
    }
    match agent {
        "aionrs" => linux_aionrs::mounts(),
        "auggie" => linux_auggie::mounts(),
        "autohand" => linux_autohand::mounts(),
        "sigit" if acp_agent_registry::sigit_linux_unix_mcp_reviewed() => LinuxMounts {
            skills: None,
            mcp: Some(LinuxMcpLaunch::SigitGateway),
        },
        _ => LinuxMounts::default(),
    }
}

pub(super) async fn prepare_linux_mcp(
    prepare: PrepareLinuxMcp,
    profile: &mut AcpLaunchProfile,
    cwd: &Path,
    servers: &[agent_client_protocol::McpServer],
) -> anyhow::Result<()> {
    prepare(profile, cwd, servers).await?;
    let current = profile.managed_mcp_current.clone()
        .ok_or_else(|| anyhow::anyhow!("Missing revocable Linux session MCP lease"))?;
    let Some((projected, approve)) = profile.managed_mcp.as_mut() else {
        anyhow::bail!("Missing reviewed Linux session MCP projection");
    };
    anyhow::ensure!(!projected.is_empty(), "Empty reviewed Linux session MCP projection");
    let binding = profile.binding.clone();
    let issue = approve.clone();
    *approve = std::sync::Arc::new(move |name, call_id, input, valid| {
        if !current() {
            binding.revoke();
            return false;
        }
        let current = current.clone();
        let binding = binding.clone();
        issue(name, call_id, input, Box::new(move || {
            if current() {
                valid()
            } else {
                binding.revoke();
                false
            }
        }))
    });
    profile.validate_managed_mcp()
}

pub(super) fn linux_reviewed_skill_target(agent: &str) -> bool {
    super::model_source::LINUX_GNU
        && match agent {
            "antigravity" => acp_agent_registry::ANTIGRAVITY_SESSION_MODEL_TARGET,
            "glm-acp-agent" => glm_acp_agent::supports_session_view_target(),
            "iflow" => true,
            #[cfg(target_os = "linux")]
            "sigit" => acp_agent_registry::sigit_linux_skill_snapshot_reviewed(),
            _ => linux_mounts(agent).skills.is_some(),
        }
}

pub fn validate(agent: &str, selected: bool) -> Result<(), Error> {
    if !selected {
        return Ok(());
    }
    // The shared Windows view is available to the native gateway. Suppliers
    // that require scanner injection need their own reviewed Windows contract.
    if cfg!(windows) {
        if acp_agent_registry::agent_registry::desktop_permission_agent(agent) == Some("antigravity")
            && acp_agent_registry::ANTIGRAVITY_SESSION_MODEL_TARGET
        {
            return Ok(());
        }
        return Err(acp_option_error(format!("{agent}: no verified Windows skill directory mount")));
    }
    if cfg!(target_os = "linux") {
        let backend = acp_agent_registry::agent_registry::desktop_permission_agent(agent);
        return if backend.is_some_and(linux_reviewed_skill_target) {
            Ok(())
        } else {
            Err(acp_option_error(format!("{agent}: no verified Linux skill directory mount")))
        };
    }
    let reason = match agent.trim().to_ascii_lowercase().as_str() {
        "codex" => return codex::validate(),
        "autohand" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "claude" | "claude code" => return Ok(()),
        "qwen" => return Ok(()),
        "gemini" => return Ok(()),
        "antigravity" if acp_agent_registry::ANTIGRAVITY_SESSION_MODEL_TARGET => return Ok(()),
        "glm-acp-agent" if glm_acp_agent::supports_session_view_target() => return Ok(()),
        "codebuddy" => return Ok(()),
        "goose" => return Ok(()),
        "grok" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "vibe" => return Ok(()),
        "vtcode" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "hermes" => return Ok(()),
        "snow" => return Ok(()),
        "stakpak" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "aionrs" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "sigit" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "copilot" => return Ok(()),
        "corust-agent" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "junie" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "kilocode" => return Ok(()),
        "kimi" => return Ok(()),
        "kiro" => return Ok(()),
        "opencode" => return Ok(()),
        "mimo-code" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "nova" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "omp" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "openclaw" => return Ok(()),
        "pi" if !cfg!(target_os = "linux") => return Ok(()),
        "poolside" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "harn" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "amp-acp" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "auggie" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "cursor" => return Ok(()),
        "cortex-code" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "deepagents" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "dirac" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "dimcode" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "droid" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "qoder" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "trae" if cfg!(all(target_os = "macos", target_arch = "aarch64")) => return Ok(()),
        "iflow" => return Ok(()),
        _ => "no verified skill directory mount branch",
    };
    Err(acp_option_error(format!("{agent}: {reason}")))
}

#[derive(Clone)]
pub struct MountedSkills(
    pub std::sync::Arc<agent_skills::session_mounts::SessionSkillView>,
    Option<std::sync::Arc<dyn Fn() -> bool + Send + Sync>>,
);
#[cfg(target_os = "linux")]
mod reviewed_snapshot;
#[cfg(target_os = "linux")]
pub use reviewed_snapshot::ReviewedSkillSnapshot;
impl PartialEq for MountedSkills {
    fn eq(&self, other: &Self) -> bool {
        self.0.fingerprint() == other.0.fingerprint()
    }
}
impl Eq for MountedSkills {}
impl super::host::SkillLease for MountedSkills {
    fn fingerprint(&self) -> &str { self.0.fingerprint() }
    fn root(&self) -> &std::path::Path { self.0.root() }
    fn validate(&self) -> Result<(), Error> {
        if self.1.as_ref().is_some_and(|current| !current()) {
            return Err(super::acp_option_error("ACP session skill selection was revised"));
        }
        self.0.validate().map_err(super::to_api_error)
    }
    #[cfg(any(unix, windows))]
    fn snapshot(&self, destination: &std::path::Path) -> Result<(), Error> {
        self.validate()?;
        self.0.snapshot(destination).map_err(super::to_api_error)?;
        self.validate()
    }
    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    fn reviewed_sigit_snapshot(
        &self,
        launch: std::sync::Arc<model_transport::RelayBinding>,
        workspace: &Path,
    ) -> anyhow::Result<ReviewedSkillSnapshot> {
        self.snapshot_for_reviewed_launch(launch, workspace)
    }
}
impl MountedSkills {
    pub fn with_current(mut self, current: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        self.1 = Some(std::sync::Arc::new(current));
        self
    }

    pub fn prepare(
        mounts: &[acp_types::SessionSkillMount],
        cwd: &std::path::Path,
        session: &str,
        security: &config_skills::SkillSecurityConfig,
        tenant: &vw_api_transport::TenantScope,
    ) -> Result<Option<Self>, Error> {
        if mounts.is_empty() {
            return Ok(None);
        }
        let binding = agent_skills::session_mounts::SessionSkillBinding {
            #[cfg(windows)]
            tenant: super::lifecycle::session_identity(tenant, session, &cwd.to_string_lossy()),
            #[cfg(not(windows))]
            tenant: serde_json::to_string(tenant)
                .map_err(super::to_api_error)?,
            project: cwd.to_path_buf(),
            session: session.to_string(),
            revision: 0,
        };
        let view =
            agent_skills::session_mounts::SessionSkillView::prepare(binding, mounts, security)
                .map_err(super::to_api_error)?;
        Ok(Some(Self(std::sync::Arc::new(view), None)))
    }
}

/// Native invocation snapshots are expanded bodies, not mount authorization.
/// Reject them before prompt assembly until a directory-backed invocation exists.
pub fn reject_expanded_invocations(
    agent: &str,
    messages: &serde_json::Value,
) -> Result<(), Error> {
    for message in messages.as_array().into_iter().flatten() {
        let content = &message["content"];
        let expanded = |text: &str| text.trim_start().starts_with("<system-reminder>\nSkill \"");
        if content.as_str().is_some_and(expanded)
            || content.as_array().is_some_and(|blocks| {
                blocks.iter().any(|block| block["text"].as_str().is_some_and(expanded))
            })
        {
            return Err(acp_option_error(format!(
                "{agent}: expanded native skill invocation cannot be forwarded; directory mounting requires adapter acceptance"
            )));
        }
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod platform_lifecycle_tests;

#[cfg(test)]
#[path = "outbound_tests.rs"]
mod outbound_tests;



pub fn prepare_supplier(agent: &str, view: Option<&MountedSkills>) -> Result<(), Error> {
    #[cfg(windows)]
    validate(agent, view.is_some())?;

    if matches!(agent, "claude" | "claude code")
        && let Some(view) = view
    {
        claude::prepare(&view.0)?;
    }
    Ok(())
}

/// Apply reviewed scanner contracts; model and credential settings stay independent.
pub fn configure_native_scanner(
    agent: &str,
    config: &mut agent_config::schema::AcpAgentConfig,
    view: Option<&MountedSkills>,
) -> Result<(), Error> {
    #[cfg(windows)]
    validate(agent, view.is_some())?;

    if agent == "grok" {
        grok::configure(config, view)?;
    } else if agent == "kimi" {
        kimi::configure(config, view)?;
    } else if agent == "dirac" {
        dirac::configure(config, view)?;
    } else if agent == "cursor" {
        cursor::configure(config, view)?;
    } else if agent == "iflow" {
        iflow::configure(config, view)?;
    } else if agent == "pi" {
        pi::configure(config, view)?;
    } else if agent == "nova" {
        nova::configure(config, view)?;
    } else if agent == "openclaw" {
        openclaw::configure(config, view)?;
    } else if agent == "opencode" {
        opencode::configure(config, view)?;
    } else if agent == "kiro" {
        kiro::configure(config, view)?;
    } else if agent == "kilocode" {
        kilocode::configure(config, view)?;
    } else if agent == "copilot" {
        copilot::configure(config, view)?;
    } else if agent == "snow" {
        snow::configure(config, view)?;
    } else if agent == "hermes" {
        hermes::configure(config, view)?;
    } else if agent == "vibe" {
        vibe::configure(config, view)?;
    } else if agent == "goose" {
        goose::configure(config, view)?;
    } else if agent == "qwen" {
        qwen::configure(config, view)?;
    } else if agent == "codebuddy" {
        codebuddy::configure(config, view)?;
    } else if agent == "gemini" {
        gemini::configure(config, view)?;
    }
    Ok(())
}
