//! 处理系统设置页面中对应功能区的消息、校验和配置持久化。


use super::messages::Message;
use desktop_config::{ConfigAccess, ConfigSaved};
use iced::Task;
use serde_json::{Value, json};

use super::messages::SettingsMessage;

fn persist_scheduler_settings(config: &ConfigAccess, patch: Value) -> Task<Message> {
    let config = config.clone();
    Task::perform(
        async move { config.patch_full_agent_config_async(json!({ "scheduler": patch })).await },
        |result| Message::ConfigSaved(ConfigSaved { tag: "scheduler", result }),
    )
}

pub fn update(app: &mut Inputs<'_>, message: SettingsMessage) -> Task<Message> {
    match message {
        SettingsMessage::SchedulerEnabledToggled(v) => {
            app.scheduler_settings.enabled = v;
            app.scheduler_settings.save_error = None;
            persist_scheduler_settings(app.config, json!({ "enabled": v }))
        }
        SettingsMessage::SchedulerMaxTasksChanged(v) => {
            app.scheduler_settings.max_tasks = v.clamp(1, 10_000);
            app.scheduler_settings.save_error = None;
            persist_scheduler_settings(app.config, json!({ "max_tasks": app.scheduler_settings.max_tasks }))
        }
        SettingsMessage::SchedulerMaxConcurrentChanged(v) => {
            app.scheduler_settings.max_concurrent = v.clamp(1, 100);
            app.scheduler_settings.save_error = None;
            persist_scheduler_settings(app.config, json!({ "max_concurrent": app.scheduler_settings.max_concurrent }))
        }
        SettingsMessage::SchedulerSave => {
            app.scheduler_settings.save_error = None;
            persist_scheduler_settings(app.config, json!({
                "max_tasks": app.scheduler_settings.max_tasks.clamp(1, 10_000),
                "max_concurrent": app.scheduler_settings.max_concurrent.clamp(1, 100),
            }))
        }
        SettingsMessage::SchedulerHelpOpen => {
            app.scheduler_settings.show_help_modal = true;
            Task::none()
        }
        SettingsMessage::SchedulerHelpClose => {
            app.scheduler_settings.show_help_modal = false;
            Task::none()
        }
        _ => Task::none(),
    }
}


pub struct Inputs<'a> {
pub scheduler_settings: &'a mut crate::app_init::state::SchedulerSettingsState,
 pub config: &'a ConfigAccess,
}

#[cfg(test)] #[path = "scheduler_tests.rs"] mod tests;
