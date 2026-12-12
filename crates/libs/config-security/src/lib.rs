//! 安全与自治策略配置模块。
//!
//! 本模块定义代理在执行工具、访问文件系统、使用沙箱、记录审计日志等场景下的安全相关配置。
//!
//! # 主要关注点
//!
//! - 代理自治等级与审批策略
//! - 工具调用的命令、路径与风险边界
//! - 沙箱与资源限制
//! - 审计与异常系统调用监控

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
pub use monitoring::{AuditConfig, SyscallAnomalyConfig};
pub use sandbox::{DockerSandboxConfig, ResourceLimitsConfig, SandboxConfig};

/// 顶层安全配置。
///
/// 聚合沙箱、资源限制、审计与异常调用检测等子系统配置。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SecurityConfig {
    /// Bash 命令执行前安全检查配置。
    #[serde(default)]
    pub bash: BashSecurityConfig,

    /// 沙箱配置。
    #[serde(default)]
    pub sandbox: SandboxConfig,

    /// 资源限制配置。
    #[serde(default)]
    pub resources: ResourceLimitsConfig,

    /// 审计配置。
    #[serde(default)]
    pub audit: AuditConfig,

    /// 系统调用异常检测配置。
    #[serde(default)]
    pub syscall_anomaly: SyscallAnomalyConfig,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            bash: BashSecurityConfig::default(),
            sandbox: SandboxConfig::default(),
            resources: ResourceLimitsConfig::default(),
            audit: AuditConfig::default(),
            syscall_anomaly: SyscallAnomalyConfig::default(),
        }
    }
}

#[cfg(test)]
mod tests;
