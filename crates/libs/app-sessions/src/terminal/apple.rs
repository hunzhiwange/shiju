use crate::resume::ResumePlan;
use std::process::Command;
use vw_api_external_session::ExternalSessionIdentity;
pub use app_session_terminal::apple::AppleTerminal;

pub fn launch_resume(
    plan: &ResumePlan,
    terminal: AppleTerminal,
    resolve_agy: impl FnOnce(&ExternalSessionIdentity, &mut Command) -> Result<(), String>,
) -> Result<(), String> {
    app_session_terminal::apple::launch_command(plan.command_with_credentials(resolve_agy)?, terminal)
}
