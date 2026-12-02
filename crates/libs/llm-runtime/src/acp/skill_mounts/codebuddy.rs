//! CodeBuddy's reviewed native scanner appends the request-owned skill view.
use agent_config::schema::AcpAgentConfig;

const ROOT_ENV: &str = "SHIJU_CODEBUDDY_SKILL_ROOT";
const HEADLESS_ENV: &str = "CODEBUDDY_FORCE_HEADLESS_BUNDLE";
const LITE_ENV: &str = "CODEBUDDY_FORCE_LITE_WB_BUNDLE";

pub(super) fn configure(
    config: &mut AcpAgentConfig,
    view: Option<&super::MountedSkills>,
) -> Result<(), super::Error> {
    let conflicts = if cfg!(windows) {
        config.env.keys().any(|key| {
            [ROOT_ENV, HEADLESS_ENV, LITE_ENV]
                .iter()
                .any(|reserved| key.eq_ignore_ascii_case(reserved))
        })
    } else {
        config.env.contains_key(ROOT_ENV)
    };
    if conflicts {
        return Err(super::super::acp_option_error(
            "conflicting CodeBuddy skill mount environment",
        ));
    }
    let root = if let Some(view) = view {
        view.0.validate().map_err(super::super::to_api_error)?;
        acp_agent_registry::verify_reviewed_agent_executable("codebuddy", &config.command)
            .map_err(super::super::to_api_error)?;
        view.0.root().to_string_lossy().into_owned()
    } else {
        // An empty selection appends no view and retains the managed command restrictions.
        String::new()
    };
    config.env.insert(ROOT_ENV.into(), root);
    config.env.insert(HEADLESS_ENV.into(), "1".into());
    config.env.insert(LITE_ENV.into(), "0".into());
    Ok(())
}

#[cfg(test)]
#[path = "codebuddy_tests.rs"]
mod tests;
