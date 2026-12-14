use super::catalog::{CatalogApp, catalog};
use acp_agent_registry::{
    AgentCommandSpec, EMPLOYEE_ACP_BACKEND, agent_registry::built_in_agent_labels,
};
use std::collections::BTreeMap;
use vw_api_app_identity::{AppId, AppRuntimeKind};

pub fn acp_registry() -> BTreeMap<String, AgentCommandSpec> {
    acp_agent_registry::built_in_agent_specs()
}

pub fn legacy_registry() -> BTreeMap<String, String> {
    acp_agent_registry::built_in_agent_registry()
}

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

pub fn catalog_with_acp() -> Vec<CatalogApp> {
    let mut apps = catalog();
    for (agent, label) in built_in_agent_labels() {
        let Some(id) = native_cli_app_id(agent) else {
            continue;
        };
        if let Some(app) = apps.iter_mut().find(|app| app.metadata.id == id) {
            app.metadata.runtime_kinds.push(AppRuntimeKind::AcpAdapter);
        } else {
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

pub fn reviewed_command(agent: &str) -> Result<Option<(String, Vec<String>)>, String> {
    require_registered(agent)?;
    acp_agent_registry::reviewed_agent_command(agent)
}

pub fn verify_reviewed_executable(agent: &str, command: &str) -> Result<(), String> {
    require_registered(agent)?;
    acp_agent_registry::verify_reviewed_agent_executable(agent, command)
}
