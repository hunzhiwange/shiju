use std::path::PathBuf;

use config_security::AutonomyConfig;
use super::{
    AutonomyLevel, CommandRiskLevel, SecurityPolicy, ShellRedirectPolicy,
    ToolOperation,
};

mod autonomy;
mod command_policy;
mod config;
mod path_policy;
mod shell_safety;

fn default_policy() -> SecurityPolicy {
    SecurityPolicy::default()
}

fn readonly_policy() -> SecurityPolicy {
    SecurityPolicy { autonomy: AutonomyLevel::ReadOnly, ..SecurityPolicy::default() }
}

fn full_policy() -> SecurityPolicy {
    SecurityPolicy { autonomy: AutonomyLevel::Full, ..SecurityPolicy::default() }
}
