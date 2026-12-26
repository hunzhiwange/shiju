use gateway_cron::CronJobDto;
pub fn job(id: &str) -> CronJobDto {
    CronJobDto {
        timezone: None,
        anchor_date: None,
        weekdays: None,
        hour: None,
        minute: None,
        starts_at: None,
        ends_at: None,

        id: id.to_string(),
        name: None,
        job_type: String::new(),
        schedule_kind: "cron".to_string(),
        expression: "0 9 * * *".to_string(),
        at: None,
        every_ms: None,
        command: "echo ok".to_string(),
        prompt: None,
        model: None,
        reasoning_effort: None,
        acp_model_source: None,
        acp_native_selection: None,
        tool_ids: None,
        agent: None,
        acp_agent: None,
        project_path: None,
        wake: false,
        fallbacks: Vec::new(),
        full_access: false,
        delivery_mode: String::new(),
        delivery_channel: None,
        delivery_to: None,
        delivery_best_effort: true,
        delete_after_run: false,
        next_run: "2026-06-12T01:02:03Z".to_string(),
        last_run: None,
        last_status: None,
        last_output: None,
        enabled: true,
    }
}

pub fn list_state() -> desktop_settings_cron::state::CronSettingsState {
    let mut state = desktop_settings_cron::state::CronSettingsState {
        jobs_loading: false,
        ..Default::default()
    };
    let mut row = job("list-job");
    row.name = Some("每日巡检".into());
    row.command = "检查运行状态并生成摘要".into();
    state.jobs = vec![row];
    state
}
