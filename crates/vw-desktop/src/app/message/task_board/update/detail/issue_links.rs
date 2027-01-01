use crate::app::{App, Message};
use desktop_task_board::detail::Operation;
use desktop_task_board::detail::issue_links::{Event, ProjectFilter, ProjectTasks};
use desktop_task_board::update::projection::task_from_agent_scheduler_snapshot;
use desktop_task_model::Task as BoardTask;
use iced::Task;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskBoardStatusResponse, AgentSchedulerTaskDetailChange as Change,
    AgentSchedulerTaskIssueLink as IssueLink,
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
                #[cfg(not(target_arch = "wasm32"))]
                let result = result.map(|mut projects| {
                    if draft.project == ProjectFilter::All
                        && let Some(removed) = app.workbench_projects.active_removed()
                    {
                        projects.retain(|project| !removed.contains(&project.directory));
                    }
                    projects
                });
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
                Event::SelectProject(project) => {
                    if let ProjectFilter::Other(path) = &project
                        && (path == &state.project
                            || !app.workspace_state.recent_projects.contains(path))
                    {
                        return Task::none();
                    }
                    let request = super::next_agent_scheduler_status_generation();
                    draft.project = project.clone();
                    draft.project_request = request;
                    draft.target = None;
                    draft.project_tasks = None;
                    let loaded =
                        move |result| detail_event(Event::ProjectTasksLoaded { request, result });
                    return match project {
                        ProjectFilter::Current => Task::none(),
                        ProjectFilter::All => {
                            let current_id = app
                                .task_board
                                .work_snapshot_project_id
                                .as_deref()
                                .map(ProjectId::from);
                            Task::perform(
                                load_all_project_tasks(state.project.clone(), current_id),
                                loaded,
                            )
                        }
                        ProjectFilter::Other(path) => {
                            Task::perform(load_project_tasks(path), loaded)
                        }
                    };
                }
                Event::Search(value) => {
                    draft.search = value;
                    draft.target = None;
                }
                Event::Pick(target) => draft.target = Some(target),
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

async fn load_project_tasks(path: String) -> Result<Vec<ProjectTasks>, String> {
    let snapshot = super::load_task_board_snapshot(&path).await?;
    let tasks = snapshot_tasks(&snapshot);
    Ok(vec![ProjectTasks {
        project_id: snapshot.project_id,
        directory: path,
        name: None,
        tasks: Some(tasks),
    }])
}

async fn load_all_project_tasks(
    current_path: String,
    current_id: Option<ProjectId>,
) -> Result<Vec<ProjectTasks>, String> {
    let client = crate::app::config::gateway_client()?;
    let projects = gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
        .agent_scheduler_work_tasks(current_id.as_ref())
        .await?;
    Ok(projects
        .into_iter()
        .filter(|project| project.directory != current_path)
        .map(|project| ProjectTasks {
            project_id: project.project_id,
            directory: project.directory,
            name: project.name,
            tasks: project.snapshot.as_ref().map(snapshot_tasks),
        })
        .collect())
}

fn snapshot_tasks(snapshot: &AgentSchedulerTaskBoardStatusResponse) -> Vec<BoardTask> {
    snapshot
        .tasks
        .iter()
        .chain(&snapshot.read_model.archived_tasks)
        .map(task_from_agent_scheduler_snapshot)
        .collect()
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
                .project_metadata(&scope)
                .await?;
            Ok(project.directory)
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
        Task::done(Message::View(Box::new(ViewMessage::OpenUrlExternal(url))))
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
