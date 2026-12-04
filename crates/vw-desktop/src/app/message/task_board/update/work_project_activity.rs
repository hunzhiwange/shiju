use desktop_task_board::work_views::{
    WORK_PROJECT_ACTIVITY_PREVIEW_SIZE, WorkProjectSidebarSection, WorkProjectTab,
};
use vw_api_agent_scheduler::AgentSchedulerProjectActivityPage;

use super::{
    App, Message, Screen, TaskBoardMessage, next_agent_scheduler_status_generation,
    resolve_task_board_scheduler_scope, task_board_project_matches,
};

const PAGE_SIZE: usize = 30;

pub(super) fn load(app: &mut App, append: bool) -> iced::Task<Message> {
    if app.navigation_tabs.screen != Screen::TaskBoard {
        return iced::Task::none();
    }
    let (Some(project_path), Some(project)) =
        (app.navigation_tabs.project_path.clone(), app.task_board.work_project.as_mut())
    else {
        return iced::Task::none();
    };
    let activity_tab = project.tab == WorkProjectTab::Activity;
    let visible_sidebar = project.sidebar_open
        && !project.collapsed_sidebar_sections.contains(&WorkProjectSidebarSection::Activity);
    let limit = if activity_tab {
        PAGE_SIZE
    } else if visible_sidebar && !append {
        WORK_PROJECT_ACTIVITY_PREVIEW_SIZE
    } else {
        return iced::Task::none();
    };
    let state = &mut project.activity;
    // An open activity tab can replace a pending sidebar preview request.
    if state.pending.is_some_and(|(_, pending_limit)| append || pending_limit >= limit) {
        return iced::Task::none();
    }
    let before = if append {
        let Some(cursor) = state.next_cursor.clone() else {
            return iced::Task::none();
        };
        Some(cursor)
    } else {
        None
    };
    let generation = next_agent_scheduler_status_generation();
    state.pending = Some((generation, limit));
    state.retry_append = None;
    let load_path = project_path.clone();
    iced::Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&load_path).await?;
            let client = crate::app::config::gateway_client()?;
            gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                .agent_scheduler_project_activity(&scope, before.as_ref(), limit)
                .await
        },
        move |result| {
            TaskBoardMessage::WorkProjectActivityLoaded {
                project_path: project_path.clone(),
                generation,
                append,
                result,
            }
            .into()
        },
    )
}

pub(super) fn refresh_preview(app: &mut App) -> iced::Task<Message> {
    if app
        .task_board
        .work_project
        .as_ref()
        .is_some_and(|project| project.tab == WorkProjectTab::Activity)
    {
        return iced::Task::none();
    }
    load(app, false)
}

pub(super) fn loaded(
    app: &mut App,
    project_path: &str,
    generation: u64,
    append: bool,
    result: Result<AgentSchedulerProjectActivityPage, String>,
) {
    if !task_board_project_matches(app, project_path) {
        return;
    }
    let Some(state) = app.task_board.work_project.as_mut().map(|project| &mut project.activity)
    else {
        return;
    };
    if !state.pending.is_some_and(|(pending, _)| pending == generation) {
        return;
    }
    state.pending = None;
    match result {
        Ok(page) => {
            if !append {
                state.entries.clear();
            }
            state.entries.extend(page.entries);
            state.next_cursor = page.next_cursor;
        }
        Err(error) => {
            tracing::debug!(%error, "load project activity failed");
            state.retry_append = Some(append);
        }
    }
}
