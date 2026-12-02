//! Snow's reviewed native scanner appends the request-owned skill view.
use agent_config::schema::AcpAgentConfig;

const ROOT_ENV: &str = "SHIJU_SNOW_SKILL_ROOT";

pub(super) fn configure(
    config: &mut AcpAgentConfig,
    view: Option<&super::MountedSkills>,
) -> Result<(), super::Error> {
    let conflict = if cfg!(windows) {
        config.env.keys().any(|key| key.eq_ignore_ascii_case(ROOT_ENV))
    } else {
        config.env.contains_key(ROOT_ENV)
    };
    if conflict {
        return Err(super::super::acp_option_error("conflicting Snow skill directory environment"));
    }
    let root = if let Some(view) = view {
        view.0.validate().map_err(super::super::to_api_error)?;
        #[cfg(windows)]
        acp_agent_registry::verify_windows_acp_installation("snow", &config.command, &config.args)
            .map_err(super::super::to_api_error)?;
        #[cfg(not(windows))]
        acp_agent_registry::verify_reviewed_agent_executable("snow", &config.command)
            .map_err(super::super::to_api_error)?;
        view.0.root().to_string_lossy().into_owned()
    } else {
        // An empty selection leaves the reviewed scanner with native roots only.
        String::new()
    };
    config.env.insert(ROOT_ENV.into(), root);
    Ok(())
}

#[cfg(test)]
#[path = "snow_tests.rs"]
mod tests;
