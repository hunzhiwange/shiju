//! 验证自动化调度与定时任务的默认配置。
// 调度器默认值决定后台任务的基础并发上限，需避免配置升级后意外漂移。
#[test]
fn automation_defaults_cover_scheduler() {
    let scheduler = super::SchedulerConfig::default();
    assert!(scheduler.enabled);
    assert_eq!(scheduler.max_tasks, 64);
    assert_eq!(scheduler.max_concurrent, 4);
}

// `enabled` 缺失时保持启用，确保旧配置升级后定时任务不会静默停用。
#[test]
fn cron_deserialization_applies_enabled_default() {
    let cron: super::CronConfig = serde_json::from_value(serde_json::json!({
        "max_run_history": 12
    }))
    .unwrap();

    assert!(cron.enabled);
    assert_eq!(cron.max_run_history, 12);
}
