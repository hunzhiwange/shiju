use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
/// 定时任务调度器配置（`[scheduler]` 配置段）。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SchedulerConfig {
    /// 是否启用内置调度循环。
    #[serde(default = "default_scheduler_enabled")]
    pub enabled: bool,
    /// 可持久化保存的定时任务数量上限。
    #[serde(default = "default_scheduler_max_tasks")]
    pub max_tasks: usize,
    /// 每次调度轮询周期内最多执行的任务数。
    #[serde(default = "default_scheduler_max_concurrent")]
    pub max_concurrent: usize,
}

fn default_scheduler_enabled() -> bool {
    true
}

fn default_scheduler_max_tasks() -> usize {
    64
}

fn default_scheduler_max_concurrent() -> usize {
    4
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            enabled: default_scheduler_enabled(),
            max_tasks: default_scheduler_max_tasks(),
            max_concurrent: default_scheduler_max_concurrent(),
        }
    }
}

/// Cron 作业配置（`[cron]` 配置段）。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CronConfig {
    /// 是否启用 cron 子系统。默认值为 `true`。
    ///
    /// - `true`：允许启动调度循环并分发到期作业。
    /// - `false`：保持调度循环关闭，但现有作业定义仍保留在磁盘中。
    ///
    /// 这是整个 cron 运行时的全局安全开关。
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 每个作业保留的历史运行记录上限。默认值为 `50`。
    ///
    /// 超过该限制时会优先裁剪最旧记录。
    /// 增大该值可保留更长审计历史，减小该值可降低存储开销。
    #[serde(default = "default_max_run_history")]
    pub max_run_history: u32,
}

fn default_max_run_history() -> u32 {
    50
}

impl Default for CronConfig {
    fn default() -> Self {
        Self { enabled: true, max_run_history: default_max_run_history() }
    }
}

fn default_true() -> bool {
    true
}
#[cfg(test)]
#[path = "automation_tests.rs"]
mod automation_tests;
