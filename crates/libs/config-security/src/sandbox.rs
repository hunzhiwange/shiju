use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Docker 沙箱配置。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct SandboxConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub docker: DockerSandboxConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DockerSandboxConfig {
    /// 执行 Shell 命令的 Docker 镜像
    ///
    /// 镜像应包含执行工具所需的基本命令（如 `sh`、`ls` 等）。
    /// 默认使用轻量级的 Alpine Linux 镜像。
    #[serde(default = "default_docker_image")]
    pub image: String,

    /// 内存限制（单位：MB）
    ///
    /// - `Some(n)`: 限制容器最大使用 n MB 内存
    /// - `None`: 不设置显式内存限制
    #[serde(default = "default_docker_memory_limit_mb")]
    pub memory_limit_mb: Option<u64>,

    /// CPU 限制
    ///
    /// - `Some(n)`: 限制容器最多使用 n 个 CPU 核心
    /// - `None`: 不设置显式 CPU 限制
    #[serde(default = "default_docker_cpu_limit")]
    pub cpu_limit: Option<f64>,

    /// 是否将根文件系统挂载为只读
    ///
    /// 启用后容器无法修改系统文件，提升安全性。
    /// 默认启用。
    #[serde(default = "default_true")]
    pub read_only_rootfs: bool,

    /// 是否将工作区挂载到容器的 `/workspace` 目录
    ///
    /// 启用后代理可以在容器内访问和修改工作区文件。
    /// 默认启用。
    #[serde(default = "default_true")]
    pub mount_workspace: bool,

    /// 工作区根目录白名单
    ///
    /// 用于验证 Docker 挂载路径的合法性。
    /// 只有在此列表中的目录才允许被挂载到容器。
    #[serde(default)]
    pub allowed_workspace_roots: Vec<String>,
}

// 默认值函数

/// 返回默认 Docker 镜像
fn default_docker_image() -> String {
    "alpine:3.20".into()
}

/// 返回默认 Docker 内存限制
fn default_docker_memory_limit_mb() -> Option<u64> {
    Some(512)
}

/// 返回默认 Docker CPU 限制
fn default_docker_cpu_limit() -> Option<f64> {
    Some(1.0)
}

/// 返回默认布尔值 `true`
fn default_true() -> bool {
    true
}

// 默认实现

impl Default for DockerSandboxConfig {
    fn default() -> Self {
        Self {
            image: default_docker_image(),
            memory_limit_mb: default_docker_memory_limit_mb(),
            cpu_limit: default_docker_cpu_limit(),
            read_only_rootfs: true,
            mount_workspace: true,
            allowed_workspace_roots: Vec::new(),
        }
    }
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
