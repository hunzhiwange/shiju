use super::*;
use taskboard::update::execution::{ExecutionState, ExecutionEffect, WakeKind};
use vw_api_agent_scheduler::AgentSchedulerWakeResponse;
use vw_api_transport::common::TimestampMs;
fn wake_agent_scheduler_after_registering_pending(
    app: &crate::app::App,
    mapper: fn(Result<AgentSchedulerWakeResponse, String>) -> TaskBoardMessage,
) -> iced::Task<crate::app::Message> {
    let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
        return iced::Task::none();
    };
    let Some(workflow) = app.task_board.task_board_settings.workflow() else {
        tracing::warn!(workflow_id = %app.task_board.task_board_settings.workflow_id,
            "agent scheduler pending registration skipped because workflow could not be resolved");
        return iced::Task::none();
    };
    let now_ms = crate::app::time::now_ms();
    let max_concurrent = Some(app.task_board.task_board_settings.max_concurrent.clamp(1, 10));
    let pending_create_requests = taskboard::helpers::execution::scheduler_pending_task_requests(
        &app.task_board.task_board_tasks, &workflow,
    );
    iced::Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&project_path).await?;
            let client = crate::app::config::gateway_client()?;
            register_pending_agent_scheduler_tasks(&client, &scope, &pending_create_requests)
                .await?;
            let response = gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                .agent_scheduler_wake(
                    &scope,
                    &vw_api_agent_scheduler::AgentSchedulerWakeRequest {
                        now_ms: TimestampMs(i64::try_from(now_ms).unwrap_or(i64::MAX)),
                        max_concurrent,
                        auto_promote_pool_tasks: true,
                    },
                )
                .await?;
            Ok(response)
        },
        move |result| Message::TaskBoard(Box::new(mapper(result))),
    )
}

pub(super) fn update(app: &mut crate::app::App, message: TaskBoardMessage) -> iced::Task<Message> {
    match message {
        TaskBoardMessage::StartExecution => return refresh_dispatch_config(app, Some(true)),
        TaskBoardMessage::StopExecution => return refresh_dispatch_config(app, Some(false)),
        TaskBoardMessage::SchedulerDispatchLoaded { request, changing, result } => {
            return apply_dispatch_config(app, request, changing, result);
        }
        _ => {}
    }
    if matches!(&message, TaskBoardMessage::ExecutionTick) {
        flush_running_task_logs_throttled(app, false, web_time::Instant::now());
        app.task_board.task_board_next_scheduler_tick_at_ms =
            next_deadline_ms(scheduler_tick_interval_secs(app));
    }
    let mut project_path = app.board_project().clone();
    let mut state = ExecutionState {
        project_path: &mut project_path,
        task_board_settings: &mut app.task_board.task_board_settings,
        task_board_tasks: &mut app.task_board.task_board_tasks,
        task_board_executor: &mut app.task_board.task_board_executor,
        automatic_dispatch_enabled: app.task_board.scheduler_dispatch_enabled == Some(true),
        effects: vec![],
    };
    let result = taskboard::update::execution::update(&mut state, message);
    let mut effects = std::mem::take(&mut state.effects);
    effects.extend(result);
    drop(state);
    let mut tasks = Vec::new();
    for effect in effects {
        match effect {
            ExecutionEffect::Message(message) => tasks.push(iced::Task::done(Message::TaskBoard(Box::new(message)))),
            ExecutionEffect::Error(error) => tasks.push(app.show_error_toast(error)),
            ExecutionEffect::SyncLogs(task) => {
                if let Some(task) = task {
                    if app.task_board.task_board_viewing_logs.as_ref().is_some_and(|viewing| viewing.id == task.id) {
                        set_viewing_logs(app, Some(task));
                    } else {
                        refresh_task_log_cache(app, &task);
                    }
                }
            },
            ExecutionEffect::Maintain(path) => tasks.push(schedule_worktree_pool_maintenance(app, &path, 0)),
            ExecutionEffect::SchedulePromote => tasks.push(schedule_auto_promote_tick_with_deadline(app)),
            ExecutionEffect::ScheduleMerge => tasks.push(schedule_auto_merge_tick_with_deadline(app)),
            ExecutionEffect::SyncStatus(path) => tasks.push(sync_agent_scheduler_status(path)),
            ExecutionEffect::SyncInFlight(path, id) => tasks.push(schedule_agent_scheduler_command_in_flight_status_sync(path, id)),
            ExecutionEffect::Command(path, task, workflow, kind, max, reason) => tasks.push(send_agent_scheduler_command(path, task, workflow, kind, max, reason)),
            ExecutionEffect::Wake(kind) => tasks.push(wake_agent_scheduler_after_registering_pending(app, match kind {
                WakeKind::Execution => TaskBoardMessage::AgentSchedulerExecutionWakeCompleted,
                WakeKind::Promote => TaskBoardMessage::AgentSchedulerPoolWakeCompleted,
                WakeKind::Merge => TaskBoardMessage::AgentSchedulerAutoMergeWakeCompleted,
            })),
            ExecutionEffect::WakeCompleted(kind) => {
                tasks.push(sync_agent_scheduler_status_for_current_project(app));
                match kind {
                    WakeKind::Execution => {}
                    WakeKind::Promote => tasks.push(schedule_auto_promote_tick_with_deadline(app)),
                    WakeKind::Merge => tasks.push(schedule_auto_merge_tick_with_deadline(app)),
                }
            }
        }
    }
    iced::Task::batch(tasks)
}

pub(super) fn dispatch_tick(app: &mut App) -> iced::Task<Message> {
    let now = crate::app::time::now_ms();
    let refresh = if now >= app.task_board.scheduler_dispatch_refresh_at_ms {
        refresh_dispatch_config(app, None)
    } else {
        iced::Task::none()
    };
    let wake = if app.task_board.scheduler_dispatch_enabled == Some(true)
        && app.resource_tabs.boards.project(&app.navigation_tabs).is_some()
        && now >= app.task_board.task_board_next_scheduler_tick_at_ms
    {
        update(app, TaskBoardMessage::ExecutionTick)
    } else {
        iced::Task::none()
    };
    iced::Task::batch([refresh, wake])
}

pub(super) fn refresh_dispatch_config(
    app: &mut App,
    enabled: Option<bool>,
) -> iced::Task<Message> {
    if app.task_board.scheduler_dispatch_request.is_some() {
        return iced::Task::none();
    }
    let request = next_agent_scheduler_status_generation();
    let changing = enabled.is_some();
    let client = crate::app::config::gateway_client();
    app.task_board.scheduler_dispatch_request = Some(request);
    iced::Task::perform(async move {
        let client = gateway_config::GatewayConfigClient::new(client?.transport().clone());
        let path = &["scheduler", "enabled"];
        if let Some(enabled) = enabled {
            client.global_config_patch_path(path, enabled.into()).await?;
        }
        client.global_config_get_path(path).await?
            .and_then(|value| value.as_bool())
            .ok_or_else(|| "Gateway scheduler status is missing".to_owned())
    }, move |result| TaskBoardMessage::SchedulerDispatchLoaded { request, changing, result }.into())
}

fn apply_dispatch_config(
    app: &mut App,
    request: u64,
    changing: bool,
    result: Result<bool, String>,
) -> iced::Task<Message> {
    if app.task_board.scheduler_dispatch_request != Some(request) {
        return iced::Task::none();
    }
    app.task_board.scheduler_dispatch_request = None;
    app.task_board.scheduler_dispatch_refresh_at_ms = crate::app::time::now_ms().saturating_add(5_000);
    match result {
        Ok(enabled) => {
            let started = enabled && app.task_board.scheduler_dispatch_enabled != Some(true);
            app.task_board.scheduler_dispatch_enabled = Some(enabled);
            app.scheduler_settings.enabled = enabled;
            if started {
                app.task_board.task_board_next_scheduler_tick_at_ms = 0;
            }
        }
        Err(error) => {
            app.task_board.scheduler_dispatch_enabled = None;
            if changing {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "更新全局任务调度失败: %s",
                    vec![truncate_for_ui(&error, TASK_LOG_UI_MAX_DETAIL_CHARS).into()],
                );
            }
        }
    }
    iced::Task::none()
}
#[cfg(test)]
#[path = "execution_tests.rs"]
mod execution_tests;
