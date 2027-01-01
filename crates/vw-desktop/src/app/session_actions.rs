use desktop_workspace::views::project::components::{
    session_actions::{Action, Edit, Find, Placement, SnoozeModal},
    session_row::SessionRowStatus,
};
use iced::Task;

use crate::app::message::{ChatMessage, ProjectMessage, ViewMessage};
use crate::app::state::{SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, ToastKind};
use crate::app::views::project::components::session_row::status_for_session;
use crate::app::{App, Message};

pub(crate) mod find;
pub(crate) mod snooze;

pub(crate) fn reset_scope(app: &mut App) {
    for sidebar in std::iter::once(&mut app.navigation_sidebar)
        .chain(app.main_windows.inactive_mut().map(|state| &mut state.navigation_sidebar))
    {
        sidebar.session_find = None;
        sidebar.snooze_modal = None;
        sidebar.custom_sections.follow_up.clear();
        sidebar.custom_sections.snooze_presets = None;
    }
    app.session_ui_projection.sidebar.get_mut().take();
}

pub(crate) fn subscription(app: &App) -> iced::Subscription<Message> {
    if app.navigation_sidebar.custom_sections.follow_up.is_empty() {
        return iced::Subscription::none();
    }
    iced::time::every(std::time::Duration::from_secs(10)).map(|_| send(Action::Check))
}

fn send(action: Action) -> Message {
    Message::View(Box::new(ViewMessage::SessionAction(action)))
}

fn copy(app: &mut App, value: String, label: &'static str) -> Task<Message> {
    Task::batch([
        iced::clipboard::write(value).map(|_: ()| Message::CopyDone),
        app.show_localized_toast(ToastKind::Success, label, vec![]),
    ])
}

fn persist(app: &mut App) -> Task<Message> {
    app.main_windows.request_all_redraws();
    let catalog = &app.navigation_sidebar.custom_sections;
    for state in app.main_windows.inactive_mut() {
        let other = &mut state.navigation_sidebar.custom_sections;
        other.follow_up.clone_from(&catalog.follow_up);
        other.snooze_presets = catalog.snooze_presets;
    }
    app.session_ui_projection.sidebar.get_mut().take();
    app.save_desktop_preference(SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, catalog.to_json())
}

fn change(
    app: &mut App,
    id: String,
    placement: Option<Placement>,
    auto: Option<bool>,
) -> Task<Message> {
    let catalog = &mut app.navigation_sidebar.custom_sections;
    let mut follow = catalog.follow_up.get(&id).copied().unwrap_or_default();
    if let Some(placement) = placement {
        follow.placement = placement;
        follow.changed_ms = runtime_time::now_ms();
    }
    if let Some(auto) = auto {
        follow.auto_settle = auto;
        if follow.placement == Placement::Active {
            follow.changed_ms = runtime_time::now_ms();
        }
    }
    if follow.placement == Placement::Active && !follow.auto_settle {
        catalog.follow_up.remove(&id);
    } else {
        catalog.follow_up.insert(id, follow);
    }
    persist(app)
}

pub(crate) fn forget(app: &mut App, ids: &[String]) -> Task<Message> {
    let entries = &mut app.navigation_sidebar.custom_sections.follow_up;
    let before = entries.len();
    for id in ids {
        entries.remove(id);
    }
    if before == entries.len() { Task::none() } else { persist(app) }
}

pub(crate) fn wake_for_message(app: &mut App, id: &str) -> Option<Task<Message>> {
    app.navigation_sidebar.custom_sections.follow_up.get(id)?;
    Some(change(app, id.to_owned(), Some(Placement::Active), None))
}

pub(crate) fn wake_for_event(app: &mut App, event: &Message) -> Option<Task<Message>> {
    if app.navigation_sidebar.custom_sections.follow_up.is_empty() {
        return None;
    }
    let Message::Chat(chat) = event else {
        return None;
    };
    let (ChatMessage::AgentStreamError(request, _)
    | ChatMessage::AgentStreamTurnFailed { id: request, .. }
    | ChatMessage::AgentStreamDone(request, ..)) = chat.as_ref()
    else {
        return None;
    };
    let id = app.find_session_by_request_id(*request)?;
    wake_for_message(app, &id)
}

pub(crate) fn reconcile(app: &mut App) -> Task<Message> {
    let now = runtime_time::now_ms();
    let catalog = &app.navigation_sidebar.custom_sections;
    if catalog.follow_up.is_empty() {
        return Task::none();
    }
    let mut changes = Vec::new();
    for (id, follow) in &catalog.follow_up {
        let session = app
            .session_state
            .sessions
            .iter()
            .chain(app.workspace_state.project_sessions.values().flatten())
            .find(|s| &s.id == id);
        let Some(session) = session else {
            if matches!(follow.placement, Placement::Snoozed(Some(until)) if until <= now) {
                changes.push((id.clone(), Placement::Active));
            }
            continue;
        };
        let status = status_for_session(app, id);
        let placement = follow.effective(now, session.time.updated, status);
        if placement != follow.placement {
            changes.push((id.clone(), placement));
        }
    }
    if changes.is_empty() {
        return Task::none();
    }
    let entries = &mut app.navigation_sidebar.custom_sections.follow_up;
    for (id, placement) in changes {
        if let Some(follow) = entries.get_mut(&id) {
            follow.placement = placement;
            follow.changed_ms = now;
            if placement == Placement::Active && !follow.auto_settle {
                entries.remove(&id);
            }
        }
    }
    persist(app)
}

pub(crate) fn open_link(app: &mut App, id: String) -> Task<Message> {
    let user_generation = app.session_state.gateway_user_generation;
    let cache = &mut app.session_state.session_view_cache;
    cache.navigation_generation = cache.navigation_generation.wrapping_add(1);
    let navigation_generation = cache.navigation_generation;
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            let client = client.map_err(|error| error.to_string())?;
            desktop_workspace::project_message::session_open::resolve_navigation(
                &client,
                id,
                None,
                String::new(),
            )
            .await
        },
        move |result| send(Action::LinkResolved { user_generation, navigation_generation, result }),
    )
}

pub(crate) fn update(app: &mut App, action: Action) -> Task<Message> {
    match action {
        Action::Find(id) => find::open(app, id),
        Action::Query(value) => find::query(app, value),
        Action::Next(forward) => find::step(app, forward),
        Action::Earlier => find::older(app),
        Action::CloseFind => {
            app.navigation_sidebar.session_find = None;
            Task::none()
        }
        Action::Regenerate(id) => {
            let Some(session) = app
                .session_state
                .sessions
                .iter()
                .chain(app.workspace_state.project_sessions.values().flatten())
                .find(|s| s.id == id)
            else {
                return Task::none();
            };
            let previous = session.title.clone();
            let directory = session.directory.clone();
            let body = vw_api_session::session::GatewaySessionTitleGenerateBody {
                content: String::new(),
                regenerate_if_title: Some(previous.clone()),
                preferred_model: None,
                acp_agent: None,
            };
            let generation = app.session_state.gateway_user_generation;
            let client = crate::app::gateway_client();
            let target = id.clone();
            let request = Task::perform(
                async move {
                    client
                        .map_err(|err| err.to_string())?
                        .session_title_generate_in_directory(&target, Some(&directory), &body)
                        .await
                        .map(|reply| reply.title)
                },
                move |title| {
                    send(Action::Regenerated {
                        generation,
                        id: id.clone(),
                        previous: previous.clone(),
                        title,
                    })
                },
            );
            Task::batch([
                request,
                app.show_localized_toast(ToastKind::Info, "正在生成会话标题…", vec![]),
            ])
        }
        Action::Regenerated { generation, id, previous, title } => {
            if generation != app.session_state.gateway_user_generation {
                return Task::none();
            }
            let Ok(title) = title else {
                return app.show_localized_toast(
                    ToastKind::Warning,
                    "未更新标题，请检查模型或会话状态",
                    vec![],
                );
            };
            let mut applied = false;
            for session in app
                .session_state
                .sessions
                .iter_mut()
                .chain(app.workspace_state.project_sessions.values_mut().flatten())
                .filter(|s| s.id == id && s.title == previous)
            {
                session.title.clone_from(&title);
                applied = true;
            }
            if applied {
                app.refresh_task_pet_session_title(&id, &title);
            }
            Task::none()
        }
        Action::CopyLink(id) => {
            let url = format!("shiju://session/{id}");
            if desktop_platform::session_link_id(&url).is_none() {
                return app.show_localized_toast(ToastKind::Warning, "该会话不支持链接", vec![]);
            }
            copy(app, url, "已复制会话链接，可粘贴到全局搜索打开")
        }
        Action::LinkResolved { user_generation, navigation_generation, result } => {
            if user_generation != app.session_state.gateway_user_generation
                || navigation_generation
                    != app.session_state.session_view_cache.navigation_generation
            {
                return Task::none();
            }
            match result {
                Ok((project, info)) if info.time.archived.is_none() && info.is_user_navigable() => {
                    crate::app::message::project::open_project_session(
                        app,
                        project,
                        info.id.clone(),
                        Some(*info),
                        None,
                    )
                }
                _ => app.show_localized_toast(
                    ToastKind::Warning,
                    "当前网关无法打开此会话，请检查账号和会话状态",
                    vec![],
                ),
            }
        }
        Action::CopyId(id) => copy(app, id, "已复制会话 ID"),
        Action::CopyBranch(directory) => {
            let generation = app.session_state.gateway_user_generation;
            let client = crate::app::gateway_client();
            Task::perform(
                async move {
                    let value =
                        client.map_err(|e| e.to_string())?.system_vcs(Some(&directory)).await?;
                    Ok(value
                        .get("branch")
                        .and_then(|v| v.as_str())
                        .filter(|name| !name.is_empty() && *name != "HEAD")
                        .map(str::to_owned))
                },
                move |result| send(Action::BranchLoaded(generation, result)),
            )
        }
        Action::BranchLoaded(generation, result) => {
            if generation != app.session_state.gateway_user_generation {
                return Task::none();
            }
            match result {
                Ok(Some(branch)) => copy(app, branch, "已复制分支名"),
                Ok(None) => app.show_localized_toast(
                    ToastKind::Warning,
                    "当前工作目录没有可复制的分支",
                    vec![],
                ),
                Err(_) => app.show_localized_toast(ToastKind::Error, "读取分支名失败", vec![]),
            }
        }
        Action::Compact(session_id, project_path) => {
            Task::done(Message::Chat(Box::new(ChatMessage::CompactSessionRequested {
                session_id,
                project_path,
            })))
        }
        Action::ProjectSettings(path) => {
            Task::done(Message::Project(Box::new(ProjectMessage::ProjectEditOpened(path))))
        }
        Action::NewChat(path) => {
            Task::done(Message::Project(Box::new(ProjectMessage::ProjectCreateSession(path))))
        }
        Action::Check => reconcile(app),
        Action::AutoSettle(id, enabled) => change(app, id, None, Some(enabled)),
        Action::Wake(id) => change(app, id, Some(Placement::Active), None),
        Action::Settle(id) => {
            if matches!(
                status_for_session(app, &id),
                SessionRowStatus::Running
                    | SessionRowStatus::Queued(_)
                    | SessionRowStatus::NeedsConfirmation
            ) {
                return app.show_localized_toast(
                    ToastKind::Warning,
                    "请等待执行和确认结束后再办结",
                    vec![],
                );
            }
            change(app, id, Some(Placement::Settled), None)
        }
        Action::Snooze(id, delay) => {
            let presets = app.navigation_sidebar.custom_sections.snooze_presets.unwrap_or_default();
            let until = if let Some(delay) = delay {
                let Some(until) = delay.deadline(chrono::Local::now(), presets) else {
                    return app.show_localized_toast(
                        ToastKind::Warning,
                        "请选择有效的未来时间",
                        vec![],
                    );
                };
                Some(until)
            } else {
                None
            };
            if status_for_session(app, &id) == SessionRowStatus::NeedsConfirmation {
                return app.show_localized_toast(ToastKind::Warning, "请先处理待确认事项", vec![]);
            }
            app.navigation_sidebar.snooze_modal = None;
            change(app, id, Some(Placement::Snoozed(until)), None)
        }
        Action::Custom(id) => {
            let presets = app.navigation_sidebar.custom_sections.snooze_presets.unwrap_or_default();
            app.navigation_sidebar.snooze_modal = Some(SnoozeModal::new(id, presets));
            Task::none()
        }
        Action::Edit(edit) => snooze::edit(app, edit),
    }
}
