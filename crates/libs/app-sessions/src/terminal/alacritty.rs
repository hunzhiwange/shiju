use crate::resume::ResumePlan;
use std::process::Command;
use vw_api_external_session::ExternalSessionIdentity;

pub fn launch_resume(
    plan: &ResumePlan,
    resolve_agy: impl FnOnce(&ExternalSessionIdentity, &mut Command) -> Result<(), String>,
) -> Result<(), String> {
    app_session_terminal::alacritty::launch_command(plan.command_with_credentials(resolve_agy)?)
}
