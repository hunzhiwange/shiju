#[derive(Debug, Clone)]
pub struct SchedulerSettingsState {
    pub enabled: bool,
    pub max_tasks: u32,
    pub max_concurrent: u32,
    pub show_help_modal: bool,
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
