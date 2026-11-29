#[derive(Debug, Clone)]
pub struct SchedulerSettingsState {
    /// 是否启用调度器
    pub enabled: bool,
    /// 最大任务数
    pub max_tasks: u32,
    /// 最大并发数
    pub max_concurrent: u32,
    /// 是否显示帮助对话框
    pub show_help_modal: bool,
    /// 保存错误信息
    pub save_error: Option<String>,
}

impl Default for SchedulerSettingsState {
    fn default() -> Self {
        Self {
            enabled: true,
            max_tasks: 64,
            max_concurrent: 4,
            show_help_modal: false,
            save_error: None,
        }
    }
}
