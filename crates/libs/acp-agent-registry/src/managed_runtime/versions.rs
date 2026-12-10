//! Read-only metadata for the gateway's installation target.

#[derive(Debug)]
pub struct AcpPinnedBuild {
    pub version: String,
    pub revision: Option<String>,
    pub engine_version: Option<String>,
}

#[derive(Debug)]
pub enum BuiltinAcpVersion {
    Managed(Option<AcpPinnedBuild>),
    ReviewedNative(&'static str),
    Native,
    Unavailable,
}

/// Check the pinned Codex build without resolving a global CLI or an npm fallback.
pub fn codex_pinned_installation_present() -> bool {
    #[cfg(target_os = "linux")]
    let reviewed = super::discover_linux_builtin_command("codex");
    #[cfg(not(target_os = "linux"))]
    let reviewed = super::reviewed_agent_command("codex");
    reviewed.is_ok_and(|entry| entry.is_some())
}

/// Describe the install route, without running a CLI or inspecting user commands.
pub fn builtin_acp_version(agent: &str) -> Option<BuiltinAcpVersion> {
    use BuiltinAcpVersion::*;

    if crate::agent_registry::built_in_agent_key(agent) != Some(agent)
        || agent == crate::EMPLOYEE_ACP_BACKEND
    {
        return None;
    }
    #[cfg(windows)]
    return Some(
        super::windows::pinned_build(agent).map_or(Unavailable, |build| Managed(Some(build))),
    );
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "linux")]
        if let Some(version) = linux_profile_version(agent) {
            return Some(version);
        }
        #[cfg(all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        if super::linux_native_only(agent) {
            return Some(
                match super::linux_cli::contract(agent, std::env::consts::ARCH).ok().flatten() {
                    Some(artifact) => Managed(Some(AcpPinnedBuild {
                        version: artifact.version,
                        revision: Some(artifact.directory),
                        engine_version: None,
                    })),
                    None => Unavailable,
                },
            );
        }
        #[cfg(unix)]
        if agent == "antigravity" && crate::ANTIGRAVITY_SESSION_MODEL_TARGET {
            return Some(ReviewedNative(crate::antigravity::REVIEWED_VERSION));
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        match agent {
            "kimi" => return Some(ReviewedNative(super::kimi_macos::REVIEWED_VERSION)),
            "grok" => return Some(ReviewedNative(super::MACOS_GROK_REVIEWED_VERSION)),
            _ => {}
        }
        if super::uses_shared_installer(agent)
            && let Some(build) = shared_build(agent)
        {
            return Some(Managed(Some(build)));
        }
        Some(if crate::builtin_agent_install_supported(agent) { Native } else { Unavailable })
    }
}

#[cfg(target_os = "linux")]
fn linux_profile_version(agent: &str) -> Option<BuiltinAcpVersion> {
    use super::linux_profiles::{self, Profile};

    let profile = linux_profiles::profile(agent);
    if !profile.install_supported()? {
        return Some(BuiltinAcpVersion::Unavailable);
    }
    let build = match profile {
        Profile::Derived { runtime, .. } => {
            runtime().ok().flatten().map(|contract| AcpPinnedBuild {
                version: contract.version,
                revision: Some(contract.revision),
                engine_version: None,
            })
        }
        Profile::SourceBuiltDerived { reviewed, recipe, .. } => {
            super::linux_source_runtime::checked_recipe(reviewed, recipe).ok().flatten().map(
                |recipe| AcpPinnedBuild {
                    version: recipe.version,
                    revision: Some(recipe.revision),
                    engine_version: None,
                },
            )
        }
        _ => linux_profile_build(agent),
    };
    Some(BuiltinAcpVersion::Managed(build))
}

pub(super) fn shared_build(agent: &str) -> Option<AcpPinnedBuild> {
    let contract = super::contract(agent)?;
    let revision = super::runtime_revision(agent, &contract).ok();
    Some(AcpPinnedBuild {
        version: contract.version,
        revision,
        engine_version: contract.engine_version,
    })
}

#[cfg(target_os = "linux")]
fn linux_profile_build(agent: &str) -> Option<AcpPinnedBuild> {
    use super::linux_profiles::{autohand, gemini, openclaw, snow};
    use serde_json::Value;

    macro_rules! manifest {
        ($path:literal) => {
            serde_json::from_str::<Value>(include_str!(concat!(
                "../../../../../patches/acp-model-source/",
                $path
            )))
            .ok()?
        };
    }

    // Linux recipes can pin a different version from the shared Darwin contract.
    // Read the same checked-in inputs used by each installer.
    let manifest = match agent {
        "autohand" => manifest!("autohand/linux-artifact.json"),
        "codebuddy" => manifest!("codebuddy/linux-artifacts.json"),
        "codex" => manifest!("codex/linux-engine.json"),
        "copilot" => manifest!("copilot/linux-artifacts.json"),
        "cortex-code" => manifest!("cortex-code/linux-artifacts.json"),
        "cursor" => manifest!("cursor/linux-artifacts.json"),
        "dimcode" => manifest!("dimcode/linux-artifacts.json"),
        "dirac" => manifest!("dirac/linux-artifacts.json"),
        "droid" => manifest!("droid/linux.json"),
        "goose" => manifest!("goose/linux-artifacts.json"),
        "grok" => manifest!("grok/linux-artifacts.json"),
        "harn" => manifest!("harn/linux.json"),
        "hermes" => manifest!("hermes/linux.json"),
        "junie" => manifest!("junie/linux-artifacts.json"),
        "kilocode" => manifest!("kilocode/linux.json"),
        "kimi" => manifest!("kimi/linux.json"),
        "kiro" => manifest!("kiro/linux.json"),
        "opencode" => manifest!("opencode/linux.json"),
        "qoder" => manifest!("qoder/linux.json"),
        "qwen" => manifest!("qwen/linux.json"),
        "vibe" => manifest!("vibe/linux.json"),
        "vtcode" => manifest!("vtcode/linux.json"),
        "gemini" | "openclaw" | "snow" => {
            let contract = super::contract(agent)?;
            let revision = match agent {
                "gemini" => gemini::REVISION.into(),
                "snow" => snow::REVISION.into(),
                _ => openclaw::revision(&contract),
            };
            return Some(AcpPinnedBuild {
                version: contract.version,
                revision: Some(revision),
                engine_version: contract.engine_version,
            });
        }
        _ => return None,
    };
    let version = match agent {
        "autohand" => manifest["autohand"]["version"].as_str(),
        "codex" => manifest["bridge_version"].as_str(),
        "hermes" => manifest["hermes"]["version"].as_str(),
        _ => manifest["version"].as_str(),
    }?;
    let revision = match agent {
        "autohand" => Some(autohand::runtime_name(std::env::consts::ARCH)),
        "codebuddy" => Some(super::codebuddy::REVISION.into()),
        "codex" => Some(super::codex::REVISION.into()),
        "droid" | "junie" => manifest["native_revision"].as_str().map(str::to_owned),
        "qwen" => manifest["managed_revision"].as_str().map(str::to_owned),
        _ => manifest["revision"]
            .as_str()
            .or_else(|| manifest["directory"].as_str())
            .map(str::to_owned),
    };
    Some(AcpPinnedBuild {
        version: version.to_owned(),
        revision,
        engine_version: manifest["engine_version"].as_str().map(str::to_owned),
    })
}
