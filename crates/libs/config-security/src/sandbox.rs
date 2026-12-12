use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Docker 沙箱配置。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct SandboxConfig {
    #[serde(default)]
    pub enabled: bool,
}

/// 资源限制配置。
///
/// 用于限制单次执行可用的内存、CPU 时间和子进程数量。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ResourceLimitsConfig {
    /// 最大内存限制，单位为 MB。
    #[serde(default = "default_max_memory_mb")]
    pub max_memory_mb: u32,

    /// 最大 CPU 时间限制，单位为秒。
    #[serde(default = "default_max_cpu_time_seconds")]
    pub max_cpu_time_seconds: u64,

    /// 最多允许创建的子进程数。
    #[serde(default = "default_max_subprocesses")]
    pub max_subprocesses: u32,

    /// 是否启用内存监控。
    #[serde(default = "default_memory_monitoring_enabled")]
    pub memory_monitoring: bool,
}

fn default_max_memory_mb() -> u32 {
    512
}

fn default_max_cpu_time_seconds() -> u64 {
    60
}

fn default_max_subprocesses() -> u32 {
    10
}

fn default_memory_monitoring_enabled() -> bool {
    true
}

impl Default for ResourceLimitsConfig {
    fn default() -> Self {
        Self {
            max_memory_mb: default_max_memory_mb(),
            max_cpu_time_seconds: default_max_cpu_time_seconds(),
            max_subprocesses: default_max_subprocesses(),
            memory_monitoring: default_memory_monitoring_enabled(),
        }
    }
}
