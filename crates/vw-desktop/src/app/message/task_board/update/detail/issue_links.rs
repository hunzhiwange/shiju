use crate::app::{App, Message};
use desktop_task_board::detail::Operation;
use desktop_task_board::detail::issue_links::{Event, ProjectTasks};
use desktop_task_board::update::projection::task_from_agent_scheduler_snapshot;
use iced::Task;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskDetailChange as Change, AgentSchedulerTaskIssueLink as IssueLink,
};
use vw_api_transport::{ProjectId, ProjectScope};

pub(super) fn update(app: &mut App, event: Event, editable: bool) -> Task<Message> {
    let event = match event {
        Event::OpenProjectTask { project_id, task_id } => {
            return open_project_task(app, project_id, task_id);
        }
        Event::ProjectTasksLoaded { request, result } => {
            if let Some(draft) = app.task_board.detail.issue_link_draft.as_mut()
                && draft.project_request == request
            {
                let error = result.as_ref().err().cloned();
                draft.project_tasks = Some(result);
                if let Some(error) = error {
                    return app.show_error_toast(error);
                }
            }
            return Task::none();
        }
        Event::ProjectTaskResolved { request, task_id, result } => {
            let state = &mut app.task_board.detail;
            if state.request != Some((request, Operation::OpenRelated)) {
                return Task::none();
            }
            state.request = None;
            state.reply_poll_generation = request;
            return match result {
                Ok(path) => Task::batch([
                    super::poll_replies(state),
                    super::super::sidebar_projects::open_task(app, path, task_id),
                ]),
                Err(error) => {
                    Task::batch([super::poll_replies(state), app.show_error_toast(error)])
                }
            };
        }
        event => event,
    };
    let state = &mut app.task_board.detail;
    if let Event::OpenWeb(url) = &event {
        return if state.data.as_ref().is_some_and(|detail| {
            detail
                .collaboration
                .issue_links
                .iter()
                .any(|link| matches!(link, IssueLink::Web { url: existing, .. } if existing == url))
        }) {
            open_web(app, url)
        } else {
            Task::none()
        };
    }
    if state.write_pending() {
        return Task::none();
    }
    if matches!(event, Event::Close) {
        state.issue_link_draft = None;
        return Task::none();
    }
    let Some(detail) = state.data.as_ref().filter(|_| editable) else {
        return Task::none();
    };
    match event {
        Event::Open => state.issue_link_draft = Some(Default::default()),
        Event::Remove(link) if detail.collaboration.issue_links.contains(&link) => {
            return super::request(
                app,
                Operation::RemoveIssueLink,
                Some(Change::RemoveIssueLink { link }),
            );
        }
        event => {
            let Some(draft) = state.issue_link_draft.as_mut() else {
                return Task::none();
            };
            match event {
                Event::Switch(kind) => draft.kind = kind,
                Event::SelectProject(path) => {
                    if path != state.project && !app.workspace_state.recent_projects.contains(&path)
                    {
                        return Task::none();
                    }
                    draft.task_id = None;
                    draft.project_tasks = None;
                    if path == state.project {
                        draft.project_path = None;
                        draft.project_request = 0;
                    } else {
                        let request = super::next_agent_scheduler_status_generation();
                        draft.project_path = Some(path.clone());
                        draft.project_request = request;
                        return Task::perform(
                            async move { load_project_tasks(&path).await },
                            move |result| {
                                detail_event(Event::ProjectTasksLoaded { request, result })
                            },
                        );
                    }
                }
                Event::Search(value) => {
                    draft.search = value;
                    draft.task_id = None;
                }
                Event::Pick(task_id) => draft.task_id = Some(task_id),
                Event::Url(value) => draft.url = value,
                Event::Title(value) => draft.title = value,
                Event::Note(action) => draft.note.perform(action),
                Event::Add => {
                    if let Some(link) = draft.link() {
                        return super::request(
                            app,
                            Operation::AddIssueLink,
                            Some(Change::AddIssueLink { link }),
                        );
                    }
                }
                _ => {}
            }
        }
    }
    Task::none()
}

async fn load_project_tasks(path: &str) -> Result<ProjectTasks, String> {
    let snapshot = super::load_task_board_snapshot(path).await?;
    let tasks = snapshot
        .tasks
        .iter()
        .chain(&snapshot.read_model.archived_tasks)
        .map(task_from_agent_scheduler_snapshot)
        .collect();
    Ok(ProjectTasks { project_id: snapshot.project_id, tasks })
}

fn open_project_task(app: &mut App, project_id: ProjectId, task_id: String) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let link = IssueLink::Task { task_id: task_id.clone(), project_id: Some(project_id.clone()) };
    if state.write_pending()
        || !state
            .data
            .as_ref()
            .is_some_and(|detail| detail.collaboration.issue_links.contains(&link))
    {
        return Task::none();
    }
    let request = super::next_agent_scheduler_status_generation();
    state.request = Some((request, Operation::OpenRelated));
    let tenant = crate::app::session_gateway::active_tenant_scope();
    Task::perform(
        async move {
            let scope = ProjectScope::new(tenant, project_id).map_err(|error| error.to_string())?;
            let client = crate::app::config::gateway_client()?;
            let project = gateway_project::GatewayProjectClient::new(client.transport().clone())
                .project_get(&scope)
                .await?;
            Ok(project.project.directory)
        },
        move |result| {
            detail_event(Event::ProjectTaskResolved { request, task_id: task_id.clone(), result })
        },
    )
}

fn detail_event(event: Event) -> Message {
    use desktop_task_board::{detail, message::TaskBoardMessage};

    TaskBoardMessage::Detail(detail::Event::IssueLinks(event)).into()
}

fn open_web(app: &mut App, url: &str) -> Task<Message> {
    use crate::app::state::ToastKind;

    let Some(url) = super::attachment_link(url) else {
        return app.show_localized_toast(
            ToastKind::Error,
            "无法打开网页：仅允许有效的 HTTP 或 HTTPS 地址",
            vec![],
        );
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        use crate::app::message::ViewMessage;
        Task::done(Message::View(ViewMessage::OpenUrlExternal(url)))
    }
    #[cfg(target_arch = "wasm32")]
    {
        if desktop_account::browser::open_external(&url) {
            Task::none()
        } else {
            app.show_localized_toast(ToastKind::Error, "无法打开链接", vec![])
        }
    }
}
