use super::*;

fn app() -> App { App::new().0 }

#[test]
fn valid_runtime_settings_schedule_persistence_task() {
    let mut app = app();
    app.runtime_settings.docker_memory_limit_mb_input = String::new();
    app.runtime_settings.docker_cpu_limit_input = "1.25".to_string();
    app.runtime_settings.reasoning_enabled_input = "auto".to_string();
    app.runtime_settings.reasoning_level_input = "high".to_string();

    let task = update(&mut app, SettingsMessage::Runtime(RuntimeMessage::DockerCpuLimitChanged("1.25".to_string())));

    assert!(iced_runtime::task::into_stream(task.collect()).is_some());
}
