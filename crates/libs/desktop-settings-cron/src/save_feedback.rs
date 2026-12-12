pub fn cron_saved(state: &mut crate::state::CronSettingsState, error: Option<String>) {
    state.save_error = error;
}

pub fn scheduler_saved(
    state: &mut crate::app_init::state::SchedulerSettingsState,
    error: Option<String>,
) {
    state.save_error = error;
}
