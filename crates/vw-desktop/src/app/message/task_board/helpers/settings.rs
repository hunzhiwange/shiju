use super::*;

pub(crate) fn save_settings(app: &mut crate::app::App) {
    use crate::app::{
        projects::save_recent_projects_meta_background,
        state::{
            RecentProjectMeta, default_recent_project_session_auto_refresh,
            default_recent_project_session_refresh_interval_seconds,
        },
    };

    if let Some(path) = app.resource_tabs.boards.project(&app.navigation_tabs) {
        let path = path.clone();
        if let Some(m) = app.workspace_state.recent_projects_meta.iter_mut().find(|m| m.path == path) {
            m.task_board_settings = Some(app.task_board.task_board_settings.clone());
        } else {
            let name = std::path::Path::new(&path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&path)
                .to_string();
            app.workspace_state.recent_projects_meta.push(RecentProjectMeta {
                path: path.clone(),
                name,
                task_board_settings: Some(app.task_board.task_board_settings.clone()),
                session_auto_refresh: default_recent_project_session_auto_refresh(),
                session_refresh_interval_seconds:
                    default_recent_project_session_refresh_interval_seconds(),
                icon: None,
                icon_color: None,
                worktree_start_command: None,
            });
        }
        save_recent_projects_meta_background(app.workspace_state.recent_projects_meta.clone());
    }
}

pub(crate) use desktop_task_board::helpers::settings::now_ms;

pub(crate) use desktop_task_board::helpers::settings::next_deadline_ms;

pub(crate) fn scheduler_tick_interval_secs(app: &crate::app::App) -> u64 {
    desktop_task_board::helpers::settings::scheduler_tick_interval_secs(&app.task_board.task_board_settings)
}

pub(crate) fn auto_promote_tick_interval_secs(app: &crate::app::App) -> u64 {
    desktop_task_board::helpers::settings::auto_promote_tick_interval_secs(&app.task_board.task_board_settings)
}

pub(crate) fn schedule_scheduler_tick(app: &crate::app::App) -> iced::Task<crate::app::Message> {
    let delay = std::time::Duration::from_secs(scheduler_tick_interval_secs(app));
    crate::app::message::after(
        delay,
        crate::app::Message::TaskBoard(Box::new(TaskBoardMessage::ExecutionTick)),
    )
}

pub(crate) fn schedule_auto_merge_tick() -> iced::Task<crate::app::Message> {
    crate::app::message::after(
        std::time::Duration::from_secs(TASK_AUTO_MERGE_TICK_INTERVAL_SECS),
        crate::app::Message::TaskBoard(Box::new(TaskBoardMessage::AutoMergeTick)),
    )
}

pub(crate) fn schedule_scheduler_tick_with_deadline(
    app: &mut crate::app::App,
) -> iced::Task<crate::app::Message> {
    desktop_task_board::helpers::settings::scheduler_deadline(
        &mut app.task_board.task_board_next_scheduler_tick_at_ms,
        &app.task_board.task_board_settings,
    );
    schedule_scheduler_tick(app)
}

pub(crate) fn schedule_auto_merge_tick_with_deadline(
    app: &mut crate::app::App,
) -> iced::Task<crate::app::Message> {
    desktop_task_board::helpers::settings::fixed_deadline(
        &mut app.task_board.task_board_next_auto_merge_tick_at_ms,
        TASK_AUTO_MERGE_TICK_INTERVAL_SECS,
    );
    schedule_auto_merge_tick()
}

pub(crate) fn schedule_auto_promote_tick_with_deadline(
    app: &mut crate::app::App,
) -> iced::Task<crate::app::Message> {
    let interval_secs = auto_promote_tick_interval_secs(app);
    desktop_task_board::helpers::settings::fixed_deadline(
        &mut app.task_board.task_board_next_auto_promote_tick_at_ms,
        interval_secs,
    );
    crate::app::message::after(
        std::time::Duration::from_secs(interval_secs),
        crate::app::Message::TaskBoard(Box::new(TaskBoardMessage::PromotePoolTasksTick)),
    )
}
#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;
