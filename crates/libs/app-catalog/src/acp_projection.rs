//! Read-only views of the existing ACP domain; registration is not availability.
use super::catalog::{CatalogApp, catalog};
use acp_agent_registry::{
    AgentCommandSpec, EMPLOYEE_ACP_BACKEND, agent_registry::built_in_agent_labels,
};
use std::collections::BTreeMap;
use vw_api_app_identity::{AppId, AppRuntimeKind};

/// Preserve all structured ACP registrations, including agents outside the native catalog.
/// Commands may be local fallbacks; use the review APIs before claiming reviewed support.
pub fn acp_registry() -> BTreeMap<String, AgentCommandSpec> {
    acp_agent_registry::built_in_agent_specs()
}

/// Preserve legacy keys without interpreting them as additional applications.
pub fn legacy_registry() -> BTreeMap<String, String> {
    acp_agent_registry::built_in_agent_registry()
}

/// Resolve an exact built-in key to its managed product identity. Alias and
/// custom registration resolution remain the ACP registry's responsibility.
pub fn native_cli_app_id(agent: &str) -> Option<AppId> {
    use AppId::*;

    Some(match agent {
        EMPLOYEE_ACP_BACKEND => ShiJu,
        "aionrs" => Aionrs,
        "amp-acp" => Amp,
        "antigravity" => Agy,
        "auggie" => Auggie,
        "autohand" => Autohand,
        "claude" => Claude,
        "codebuddy" => CodeBuddy,
        "codex" => Codex,
        "copilot" => Copilot,
        "corust-agent" => CorustAgent,
        "cortex-code" => CortexCode,
        "cursor" => Cursor,
        "deepagents" => DeepAgents,
        "dimcode" => DimCode,
        "dirac" => Dirac,
        "droid" => Droid,
        "gemini" => Gemini,
        "glm-acp-agent" => GlmAgent,
        "goose" => Goose,
        "grok" => GrokBuild,
        "harn" => Harn,
        "hermes" => Hermes,
        "iflow" => Iflow,
        "junie" => Junie,
        "kilocode" => KiloCode,
        "kimi" => Kimi,
        "kiro" => Kiro,
        "mimo-code" => MiMoCode,
        "nova" => Nova,
        "omp" => Omp,
        "openclaw" => OpenClaw,
        "opencode" => OpenCode,
        "pi" => Pi,
        "poolside" => Poolside,
        "qoder" => Qoder,
        "qwen" => Qwen,
        "sigit" => Sigit,
        "snow" => Snow,
        "stakpak" => Stakpak,
        "trae" => Trae,
        "vibe" => Vibe,
        "vtcode" => VtCode,
        _ => return None,
    })
}

/// Project every classified ACP product while preserving ordinary catalog entries.
pub fn catalog_with_acp() -> Vec<CatalogApp> {
    let mut apps = catalog();
    for (agent, label) in built_in_agent_labels() {
        let Some(id) = native_cli_app_id(agent) else {
            continue;
        };
        if let Some(app) = apps.iter_mut().find(|app| app.metadata.id == id) {
            app.metadata.runtime_kinds.push(AppRuntimeKind::AcpAdapter);
        } else {
            // Leave executable names to product-specific discovery. ACP launch
            // commands can identify adapters, package runners or gateway workers.
            let (name, cli) = match id {
                AppId::ShiJu => ("ShiJu CLI", Some("shiju")),
                _ => (label, None),
            };
            apps.push(CatalogApp::acp_native_cli(id, name, cli));
        }
    }
    apps
}

fn require_registered(agent: &str) -> Result<(), String> {
    if acp_registry().contains_key(agent) {
        Ok(())
    } else {
        Err("Unknown structured ACP registration".into())
    }
}

/// Keep missing artifacts, checksum/version failures and absent review contracts distinct.
/// `Ok(None)` means no review contract, never that an adapter is installed or approved.
pub fn reviewed_command(agent: &str) -> Result<Option<(String, Vec<String>)>, String> {
    require_registered(agent)?;
    acp_agent_registry::reviewed_agent_command(agent)
}

/// Delegate executable checks to the owner of the pinned review contracts.
pub fn verify_reviewed_executable(agent: &str, command: &str) -> Result<(), String> {
    require_registered(agent)?;
    acp_agent_registry::verify_reviewed_agent_executable(agent, command)
}
