//! Kiro's reviewed native scanner appends the request-owned skill view.
use agent_config::schema::AcpAgentConfig;

const ROOT_ENV: &str = "SHIJU_KIRO_SKILL_ROOT";

pub(super) fn configure(
    config: &mut AcpAgentConfig,
    view: Option<&super::MountedSkills>,
) -> Result<(), super::Error> {
    // Windows environment names are case insensitive. Check before adding the
    // owned view, including overrides that replace the scanner's configuration.
    if config.env.keys().any(|key| {
        [
            ROOT_ENV,
            "KIRO_KAS_SERVER_PATH",
            "KIRO_KAS_NODE_PATH",
            "KAS_BUNDLE_PATH",
            "KIRO_AGENT_CONFIG_DIR",
            "ASBX_KIRO_MANDATORY_MCPS",
        ]
        .iter()
        .any(|reserved| key.eq_ignore_ascii_case(reserved))
    }) {
        return Err(super::super::acp_option_error("conflicting Kiro skill directory environment"));
    }
    let root = if let Some(view) = view {
        view.0.validate().map_err(super::super::to_api_error)?;
        acp_agent_registry::verify_reviewed_agent_executable("kiro", &config.command)
            .map_err(super::super::to_api_error)?;
        view.0.root().to_string_lossy().into_owned()
    } else {
        // Keep the terminal adapter active with no additional skill directory.
        String::new()
    };
    config.env.insert(ROOT_ENV.into(), root);
    Ok(())
}

#[cfg(test)]
#[path = "kiro_tests.rs"]
mod tests;
