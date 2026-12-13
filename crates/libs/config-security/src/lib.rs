use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

mod autonomy;
mod bash;
mod monitoring;
mod sandbox;

pub use autonomy::{
    AutonomyConfig, AutonomyLevel, IdentityConfig, SecretsConfig,
    ShellRedirectPolicy,
};
pub use bash::{BashPolicyChecksConfig, BashSecurityConfig, BashValidatorChecksConfig};
pub use monitoring::AuditConfig;
pub use sandbox::{DockerSandboxConfig, ResourceLimitsConfig, SandboxConfig};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SecurityConfig {
    #[serde(default)]
    pub bash: BashSecurityConfig,

    #[serde(default)]
    pub sandbox: SandboxConfig,

    #[serde(default)]
    pub resources: ResourceLimitsConfig,

    #[serde(default)]
    pub audit: AuditConfig,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            bash: BashSecurityConfig::default(),
            sandbox: SandboxConfig::default(),
            resources: ResourceLimitsConfig::default(),
            audit: AuditConfig::default(),
        }
    }
}

#[cfg(test)]
mod tests;
