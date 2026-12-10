//! Supplier-owned Linux install profiles. Host projections retain separate authorization gates.
use crate::install::InstallLog;
use std::{future::Future, path::Path, pin::Pin};

use super::{copilot, junie};

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
use super::{
    linux_cli::{Artifact, manifest_artifact},
    omp, stakpak, vtcode,
};

pub(super) type InstallFuture<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;
pub(super) type Discover = fn(&Path) -> Result<Option<(String, Vec<String>)>, String>;

#[derive(Clone, Copy)]
pub(super) enum Profile {
    /// Preserve the existing route. This supplies no new reviewed Linux entry.
    Existing,
    /// Preserve the existing native CLI installer, with no reviewed host entry.
    Local,
    /// Reserve the route and reject installation until a target is reviewed.
    Unavailable,
    /// Install and rediscover pinned artifacts on reviewed targets.
    Reviewed(&'static Reviewed),
    /// Verify the installed artifact while keeping the backend's native permission rules.
    ReviewedLocal(&'static Reviewed),
    /// Host-owned sessions derive a fresh payload from a verified installation.
    #[allow(dead_code, reason = "supplier opts in after its release contract is reviewed")]
    Derived {
        reviewed: &'static Reviewed,
        runtime: super::linux_session_runtime::ContractForTarget,
    },
    /// Authorize a fixed build recipe before artifact digests are available.
    #[allow(dead_code, reason = "supplier opts in after its source recipe is reviewed")]
    SourceBuiltDerived {
        reviewed: &'static Reviewed,
        recipe: super::linux_source_runtime::RecipeForTarget,
        build: super::linux_source_runtime::Build,
    },
}

pub(super) struct Reviewed {
    pub(super) supports_target: fn() -> bool,
    pub(super) discover: Discover,
    pub(super) discover_host: Option<Discover>,
    pub(super) install: for<'a> fn(&'a mut InstallLog) -> InstallFuture<'a>,
    pub(super) verify_launch: fn(&Path, &Path, &[String]) -> Result<(), String>,
}

impl Profile {
    pub(super) fn install_supported(self) -> Option<bool> {
        match self {
            Self::Existing | Self::Local => None,
            Self::Unavailable => Some(false),
            Self::SourceBuiltDerived { reviewed, recipe, .. } => Some(
                super::linux_source_runtime::checked_recipe(reviewed, recipe)
                    .is_ok_and(|recipe| recipe.is_some())
            ),
            Self::Derived { reviewed, runtime } => Some(
                super::linux_session_runtime::supports(reviewed, runtime)
            ),
            Self::Reviewed(reviewed) | Self::ReviewedLocal(reviewed) => Some(reviewed.supports_current_target()),
        }
    }
}

impl Reviewed {
    pub(super) fn supports_current_target(&self) -> bool {
        cfg!(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))
            && (self.supports_target)()
    }
}

const JUNIE: Reviewed = Reviewed {
    supports_target: junie::supports_current_target,
    discover: junie::discover,
    discover_host: None,
    install: |log| Box::pin(junie::install(log)),
    verify_launch: junie::verify_launch,
};

// A supplier can enable its slot in its own file by selecting Reviewed with a
// target gate, a pinned install and a verifier shared by discovery and spawn.
// Stage privately and verify before publishing. Discovery rechecks concurrent
// winners. A launch verifier must reject owned entries on unsupported targets.
// Only set discover_host for a reviewed host artifact. Its identity passes
// through the review API; capabilities and isolated launch still gate usage.
#[path = "linux_profiles/aionrs.rs"]
mod aionrs;
#[path = "linux_profiles/auggie.rs"]
mod auggie;
#[path = "linux_profiles/autohand.rs"]
pub(super) mod autohand;
#[path = "linux_profiles/claude.rs"]
mod claude;
#[path = "linux_profiles/cortex_code.rs"]
mod cortex_code;
#[path = "linux_profiles/cursor.rs"]
mod cursor;
#[path = "linux_profiles/deepagents.rs"]
mod deepagents;
#[path = "linux_profiles/dimcode.rs"]
mod dimcode;
#[path = "linux_profiles/dirac.rs"]
mod dirac;
#[path = "linux_profiles/gemini.rs"]
pub(super) mod gemini;
#[path = "linux_profiles/glm_acp_agent.rs"]
mod glm_acp_agent;
#[path = "linux_profiles/grok.rs"]
mod grok;
#[path = "linux_profiles/hermes.rs"]
mod hermes;
#[path = "linux_profiles/kilocode.rs"]
mod kilocode;
#[path = "linux_profiles/kimi.rs"]
mod kimi;
#[path = "linux_profiles/kiro.rs"]
mod kiro;
#[path = "linux_profiles/nova.rs"]
mod nova;
#[path = "linux_profiles/openclaw.rs"]
pub(super) mod openclaw;
#[path = "linux_profiles/opencode.rs"]
mod opencode;
#[path = "linux_profiles/pi.rs"]
mod pi;
#[path = "linux_profiles/sigit.rs"]
pub(super) mod sigit;
#[path = "linux_profiles/snow.rs"]
pub(super) mod snow;

pub(super) fn profile(agent: &str) -> Profile {
    match agent {
        "codebuddy" => super::codebuddy::PROFILE,
        "codex" => super::codex::PROFILE,
        "copilot" => Profile::Reviewed(&copilot::PROFILE),
        "aionrs" => aionrs::PROFILE,
        "auggie" => auggie::PROFILE,
        "autohand" => autohand::PROFILE,
        "claude" => claude::PROFILE,
        "cortex-code" => cortex_code::PROFILE,
        "cursor" => cursor::PROFILE,
        "deepagents" => deepagents::PROFILE,
        "dimcode" => dimcode::PROFILE,
        "dirac" => dirac::PROFILE,
        #[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        "droid" => super::droid::PROFILE,
        #[cfg(not(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64"))))]
        "droid" => Profile::Unavailable,
        "gemini" => gemini::PROFILE,
        "glm-acp-agent" => glm_acp_agent::PROFILE,
        "grok" => grok::PROFILE,
        "hermes" => hermes::PROFILE,
        "kilocode" => kilocode::PROFILE,
        "kimi" => kimi::PROFILE,
        "kiro" => kiro::PROFILE,
        "nova" => nova::PROFILE,
        "openclaw" => openclaw::PROFILE,
        "opencode" => opencode::PROFILE,
        "pi" => pi::PROFILE,
        "sigit" => sigit::default_profile(),
        "snow" => snow::PROFILE,
        "junie" => Profile::Reviewed(&JUNIE),
        "goose" => super::goose::PROFILE,
        "harn" => super::harn::PROFILE,
        "qoder" => super::qoder::PROFILE,
        "qwen" => super::qwen::PROFILE,
        "vibe" => super::vibe::PROFILE,
        #[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        "vtcode" => vtcode::PROFILE,
        _ => Profile::Existing,
    }
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "linux_profiles/corust_agent.rs"]
mod corust_agent;
#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "linux_profiles/mimo_code.rs"]
mod mimo_code;
#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "linux_profiles/poolside.rs"]
mod poolside;
#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "linux_profiles/trae.rs"]
mod trae;

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
pub(super) fn artifact(agent: &str, arch: &str) -> Result<Option<Artifact>, String> {
    let triple = format!("{arch}-unknown-linux-gnu");
    match agent {
        "corust-agent" => corust_agent::artifact(&triple),
        "mimo-code" => mimo_code::artifact(&triple),
        "omp" => manifest_artifact(omp::MANIFEST, &triple, |manifest, _| {
            manifest.directory = Some(format!("omp-{}-linux-cli-{arch}", manifest.version));
        }),
        "poolside" => poolside::artifact(&triple),
        "stakpak" => manifest_artifact(stakpak::LINUX_CLI_CONTRACT, arch, |manifest, _| {
            manifest.archive_entry = Some(manifest.bin.clone());
        }),
        "trae" => trae::artifact(arch),
        "vtcode" => manifest_artifact(vtcode::LINUX_CLI_CONTRACT, arch, |_, _| {}),
        _ => Ok(None),
    }
}
