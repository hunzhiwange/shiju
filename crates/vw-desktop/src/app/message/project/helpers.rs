use crate::app::i18n::project::ProjectFeedback;
use crate::app::message::project::ProjectMessage;
use crate::app::{App, Message};
use iced::Task;

pub(crate) fn collect_local_attachments(
    app: &App,
    picked: Vec<String>,
) -> (Vec<String>, Vec<ProjectFeedback>) {
    desktop_workspace::project_message::attachments::collect_local_attachments(
        &app.session_state.files,
        app.navigation_tabs.project_path.as_deref(),
        app.multimodal_settings.max_images as usize,
        app.multimodal_settings.max_image_size_mb as usize,
        picked,
    )
}

pub(crate) fn append_local_attachments(app: &mut App, picked: Vec<String>) {
    let (accepted, errors) = collect_local_attachments(app, picked);
    if !accepted.is_empty() {
        app.session_state.files.extend(accepted);
    }
    if !errors.is_empty() {
        let fallback =
            errors.iter().map(|error| error.fallback.as_str()).collect::<Vec<_>>().join("\n");
        let message = crate::app::i18n::format::Message::lines(
            errors
                .into_iter()
                .map(|error| crate::app::i18n::format::Message::new(error.source, error.arguments))
                .collect(),
        );
        app.push_notification(fallback);
        app.notification_state.notifications.last_mut().expect("notification was inserted").localized_message =
            Some(message);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use desktop_workspace::project_message::attachments::persist_clipboard_image_attachment;

pub use desktop_workspace::project_message::data::FileTreeIndexSnapshot;

pub(crate) fn refresh_file_index(app: &mut App) -> Task<Message> {
    let Some(root) = app.navigation_tabs.project_path.clone() else {
        return Task::none();
    };
    refresh_project_tree(app, root, false)
}

pub(super) fn refresh_project_tree(app: &mut App, root: String, after_edit: bool) -> Task<Message> {
    let state = &mut app.workspace_state;
    state.next_tree_refresh = state.next_tree_refresh.wrapping_add(1);
    let request_id = state.next_tree_refresh;
    let project_path = root.clone();
    let (task, handle) = Task::perform(
        async move {
            if after_edit {
                // Coalesce rapid edits before starting the recursive directory listing.
                crate::app::message::sleep(std::time::Duration::from_millis(200)).await;
            }
            let snapshot = load_tree_snapshot(&project_path, !after_edit).await;
            ProjectMessage::FileTreeSnapshotReady { project_path, request_id, snapshot }
        },
        |msg| Message::Project(Box::new(msg)),
    )
    .abortable();
    state.tree_refreshes.insert(root, (request_id, handle.abort_on_drop()));
    task
}

async fn load_tree_snapshot(
    project_path: &str,
    allow_local_scan: bool,
) -> Option<FileTreeIndexSnapshot> {
    let cache_directory =
        crate::app::project_dirs().map(|dirs| dirs.data_local_dir().join("file_index_cache"));
    let (snapshot, fallback_error) = desktop_workspace::project_message::tasks::refresh_index(
        gateway_client(),
        crate::app::session_gateway::active_tenant_scope(),
        project_path.to_string(),
        cache_directory,
        allow_local_scan,
    )
    .await;
    if let Some(error) = fallback_error {
        if gateway_http::is_gateway_unavailable_error(&error) {
            tracing::debug!(
                target: "vw_desktop",
                project_path,
                error = %error,
                "failed to refresh file index from gateway"
            );
        } else {
            tracing::warn!(
                target: "vw_desktop",
                project_path,
                error = %error,
                "failed to refresh file index from gateway"
            );
        }
    }
    snapshot
}



pub(crate) fn find_session_project_path(app: &App, session_id: &str) -> Option<String> {
    desktop_workspace::project_message::data::find_session_project_path(
        &app.workspace_state.project_sessions,
        app.navigation_tabs.project_path.as_deref(),
        session_id,
    )
}

pub(crate) fn now_ms() -> u64 {
    crate::app::time::now_ms()
}

fn gateway_client() -> Result<vw_gateway_client::GatewayClient, String> {
    crate::app::gateway_client()
}


#[cfg(test)]
pub(crate) async fn resolve_gateway_file_context(
    project_path: &str,
) -> Result<GatewayFileContext, String> {
    desktop_workspace::project_message::gateway::resolve_gateway_file_context(
        &gateway_client()?,
        &crate::app::session_gateway::active_tenant_scope(),
        project_path,
    )
    .await
}

pub(crate) use desktop_workspace::project_message::data::map_loaded_project_info;

#[allow(dead_code)]
pub(crate) async fn load_gateway_recent_projects()
-> Result<Vec<crate::app::RecentProjectMeta>, String> {
    let projects = gateway_client()?.cli_workbench_project_catalog().await?;

    Ok(projects
        .into_iter()
        .filter(|project| !project.directory.trim().is_empty())
        .map(|project| crate::app::RecentProjectMeta {
            path: project.directory,
            name: project.name,
            task_board_settings: None,
            session_auto_refresh: crate::app::state::default_recent_project_session_auto_refresh(),
            session_refresh_interval_seconds:
                crate::app::state::default_recent_project_session_refresh_interval_seconds(),
            icon: None,
            icon_color: None,
            worktree_start_command: None,
        })
        .collect())
}

pub(crate) async fn resolve_gateway_project_id(path: &str) -> Result<String, String> {
    let client = gateway_client()?;
    gateway_project::GatewayProjectClient::new(client.transport().clone())
        .git_resolve(client.endpoint().tenant_scope(), path)
        .await
        .map(|checkout| checkout.project_id.0)
}

pub(crate) async fn list_gateway_project_sessions(
    client: &vw_gateway_client::GatewayClient,
    project_path: &str,
) -> Result<Vec<session_info::Info>, String> {
    desktop_workspace::project_message::gateway::list_gateway_project_sessions(client, project_path)
        .await
}

pub(crate) async fn gateway_session_project_path(
    client: &vw_gateway_client::GatewayClient,
    info: &session_info::Info,
) -> Result<String, String> {
    desktop_workspace::project_message::gateway::gateway_session_project_path(client, info).await
}

pub(crate) fn load_project_info_task(project_path: String) -> Task<Message> {
    Task::perform(
        async move {
            let client = gateway_client()?;
            gateway_project::GatewayProjectClient::new(client.transport().clone())
                .resolve_project_metadata(
                    client.endpoint().tenant_scope(),
                    &vw_api_project::ResolveProjectRequest {
                        directory: project_path.clone(),
                        create_if_missing: true,
                    },
                )
                .await
                .map(|project| map_loaded_project_info(project_path, project))
        },
        |res| Message::Project(Box::new(ProjectMessage::ProjectInfoLoaded(res))),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_missing_project_time(app: &App) -> Task<Message> {
    if !app.workspace_state.project_is_git_repo
        || app.workspace_state.project_updated_at_ms.is_some()
    {
        return Task::none();
    }
    let Some(path) = app.navigation_tabs.project_path.clone() else {
        return Task::none();
    };
    let owner = app.main_window_id;
    // The gateway normally supplies this timestamp. Read the local fallback
    // once on a worker, never during layout or painting.
    Task::perform(
        crate::app::message::spawn_blocking_opt(move || {
            let modified_ms =
                desktop_chat_view::utils::time::project_last_modified_ms(None, Some(&path))?;
            Some((path, modified_ms))
        }),
        move |result| {
            let Some((project_path, modified_ms)) = result else { return Message::None };
            let message = Message::Project(Box::new(ProjectMessage::ProjectModifiedTimeLoaded {
                project_path,
                modified_ms,
            }));
            match owner {
                Some(id) => crate::app::impls::wrap_for_window(id, message),
                None => message,
            }
        },
    )
}

pub(crate) async fn load_project_worktree_picker_options(
    project_path: &str,
) -> Result<Vec<(String, String)>, String> {
    desktop_workspace::project_message::gateway::load_project_worktree_picker_options(
        &gateway_client()?,
        &crate::app::session_gateway::active_tenant_scope(),
        project_path,
    )
    .await
}

pub(crate) async fn create_gateway_session_worktree(
    project_path: String,
    requested_name: String,
) -> Result<String, String> {
    desktop_workspace::project_message::gateway::create_gateway_session_worktree(
        &gateway_client()?,
        &crate::app::session_gateway::active_tenant_scope(),
        project_path,
        requested_name,
    )
    .await
}

pub(crate) async fn delete_gateway_worktree(
    project_path: &str,
    directory: &str,
    force: bool,
) -> Result<(), String> {
    desktop_workspace::project_message::gateway::delete_gateway_worktree(
        &gateway_client()?,
        &crate::app::session_gateway::active_tenant_scope(),
        project_path,
        directory,
        force,
    )
    .await
}

pub(crate) async fn reset_gateway_worktree(
    project_path: &str,
    directory: &str,
) -> Result<(), String> {
    desktop_workspace::project_message::gateway::reset_gateway_worktree(
        &gateway_client()?,
        &crate::app::session_gateway::active_tenant_scope(),
        project_path,
        directory,
    )
    .await
}

pub(crate) use desktop_workspace::project_message::paths::relative_to_project;

pub(crate) async fn gateway_import_local_paths(
    project_path: &str,
    target_directory: &str,
    source_paths: Vec<String>,
) -> Result<vw_api_file::file::LocalImportResponse, String> {
    desktop_workspace::project_message::gateway::gateway_import_local_paths(
        &gateway_client()?,
        &crate::app::session_gateway::active_tenant_scope(),
        project_path,
        target_directory,
        source_paths,
    )
    .await
}

pub(super) async fn gateway_create_path(
    root: &str,
    path: &str,
    kind: vw_api_file::file::FileNodeKind,
) -> Result<(), String> {
    let client = gateway_client()?;
    desktop_workspace::project_message::gateway::resolve_gateway_file_context(
        &client,
        client.endpoint().tenant_scope(),
        root,
    )
    .await?
    .create_path(&client, path, kind)
    .await
}

pub(crate) async fn gateway_move_path(
    project_path: &str,
    from_path: &str,
    to_path: &str,
) -> Result<(), String> {
    desktop_workspace::project_message::gateway::gateway_move_path(
        &gateway_client()?,
        &crate::app::session_gateway::active_tenant_scope(),
        project_path,
        from_path,
        to_path,
    )
    .await
}

pub(crate) async fn gateway_copy_path(
    project_path: &str,
    from_path: &str,
    to_path: &str,
) -> Result<(), String> {
    desktop_workspace::project_message::gateway::gateway_copy_path(
        &gateway_client()?,
        &crate::app::session_gateway::active_tenant_scope(),
        project_path,
        from_path,
        to_path,
    )
    .await
}

pub(super) async fn gateway_duplicate_path(
    project_path: &str,
    path: &str,
) -> Result<Option<String>, String> {
    desktop_workspace::project_message::gateway::gateway_duplicate_path(
        &gateway_client()?,
        &crate::app::session_gateway::active_tenant_scope(),
        project_path,
        path,
    )
    .await
}

pub(crate) async fn gateway_delete_path(
    project_path: &str,
    path: &str,
    recursive: bool,
) -> Result<(), String> {
    desktop_workspace::project_message::gateway::gateway_delete_path(
        &gateway_client()?,
        &crate::app::session_gateway::active_tenant_scope(),
        project_path,
        path,
        recursive,
    )
    .await
}

pub(crate) fn run_find_task(
    request_id: u64,
    tab_id: String,
    title: String,
    scope_path: String,
    query: String,
    replace_text: String,
    case_sensitive: bool,
    whole_word: bool,
    use_regex: bool,
    files: Vec<String>,
) -> Task<Message> {
    desktop_workspace::project_message::tasks::run_find_task(
        request_id,
        tab_id,
        title,
        scope_path,
        query,
        replace_text,
        case_sensitive,
        whole_word,
        use_regex,
        files,
    )
    .map(|event| Message::Project(Box::new(event.into_message())))
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub(crate) fn load_prepared_session_open_from_ui_store_task(
    project_path: String,
    session_id: String,
    open_generation: u64,
    show_reasoning_summary: bool,
) -> Task<Message> {
    let target_session_id = session_id.clone();
    let target_project_path = project_path.clone();
    Task::perform(
        async move {
            let client = crate::app::gateway_client()?;
            let mut loaded = gateway_session::GatewaySessionClient::new(client.transport().clone())
                .session_ui_get_without_raw(&session_id, Some(&project_path))
                .await?
                .filter(|loaded| !loaded.session.messages.is_empty())
                .ok_or_else(|| "session UI store has no message history".to_string())?;
            let step_llm_raw = std::mem::take(&mut loaded.step_llm_raw);
            let llm_raw_step_indices = std::mem::take(&mut loaded.llm_raw_step_indices);
            let agent_binding = loaded.agent_binding;
            let mut session = loaded.session;

            crate::app::session::backfill_message_models_from_steps(
                &mut session.messages,
                &session.steps,
            );

            crate::app::message::spawn_blocking_opt(move || {
                let mut prepared = crate::app::session::prepare_session_open_from_ui_store(
                    session,
                    show_reasoning_summary,
                );
                prepared.agent_binding = agent_binding;
                prepared.step_llm_raw = step_llm_raw;
                prepared.llm_raw_step_indices = llm_raw_step_indices;
                Some(prepared)
            })
            .await
            .ok_or_else(|| "session UI preparation task did not complete".to_string())
        },
        move |result| {
            Message::Project(Box::new(ProjectMessage::SessionOpenPrepared {
                target_session_id,
                project_path: target_project_path,
                open_generation,
                source: super::PreparedSessionOpenSource::UiStore,
                result,
            }))
        },
    )
}

pub(crate) fn load_prepared_session_open_from_gateway_task(
    project_path: String,
    session_id: String,
    open_generation: u64,
    show_reasoning_summary: bool,
) -> Task<Message> {
    let target_session_id = session_id.clone();
    let target_project_path = project_path.clone();
    Task::perform(
        async move {
            tracing::info!(
                target: "vw_desktop",
                session_id = %session_id,
                project_path = %project_path,
                "loading prepared session history from gateway"
            );
            let client = crate::app::gateway_client()?;
            prepare_gateway_session_open(
                &client,
                &session_id,
                &project_path,
                show_reasoning_summary,
            )
            .await
        },
        move |result| {
            Message::Project(Box::new(ProjectMessage::SessionOpenPrepared {
                target_session_id,
                project_path: target_project_path,
                open_generation,
                source: super::PreparedSessionOpenSource::RemoteHistory,
                result,
            }))
        },
    )
}

pub(crate) async fn prepare_gateway_session_open(
    client: &vw_gateway_client::GatewayClient,
    session_id: &str,
    directory: &str,
    show_reasoning_summary: bool,
) -> Result<crate::app::session::PreparedSessionOpen, String> {
    let (summary, page) = desktop_session::session_gateway::gateway_bounded_session_open_with_client(
        client, session_id, directory,
    )
    .await?;
    if summary.id != session_id {
        return Err("Gateway returned history for a different session".into());
    }
    crate::app::message::spawn_blocking_opt(move || {
        Some(crate::app::session::prepare_bounded_session_open(
            summary,
            page,
            show_reasoning_summary,
        ))
    })
    .await
    .ok_or_else(|| "session history preparation task did not complete".to_string())
}

pub(crate) fn load_session_history_page_task(
    project_path: String,
    session_id: String,
    open_generation: u64,
    requested_cursor: String,
) -> Task<Message> {
    let response_session_id = session_id.clone();
    let response_cursor = requested_cursor.clone();
    Task::perform(
        async move {
            let client = crate::app::gateway_client()?;
            let page =
                desktop_session::session_gateway::gateway_session_message_page_before_with_client(
                    &client,
                    &session_id,
                    &project_path,
                    requested_cursor,
                )
                .await?;
            Ok(crate::app::session::prepare_timeline_page(&session_id, page))
        },
        move |result| {
            Message::Project(Box::new(ProjectMessage::SessionHistoryPageLoaded {
                session_id: response_session_id,
                open_generation,
                requested_cursor: response_cursor,
                result,
            }))
        },
    )
}

fn ui_event(event: desktop_chat_view::preparation_tasks::UiEvent) -> Message {
    match event {
        desktop_chat_view::preparation_tasks::UiEvent::None => Message::None,
        desktop_chat_view::preparation_tasks::UiEvent::Prepared {
            session_id,
            stream_generation,
            phase,
        } => Message::Project(Box::new(ProjectMessage::SessionUiPrepared {
            session_id,
            stream_generation,
            phase,
        })),
    }
}
pub(crate) fn prepare_session_ui_task(
    session_id: String,
    chat: crate::app::session::SharedChatMessages,
    chunk_start_idx: usize,
    is_base: bool,
    show_reasoning_summary: bool,
) -> Task<Message> {
    desktop_chat_view::preparation_tasks::prepare_session_ui_task(
        session_id,
        chat,
        chunk_start_idx,
        is_base,
        show_reasoning_summary,
    )
    .map(ui_event)
}
pub(crate) fn prepare_stream_message_ui_task(
    session_id: String,
    message: crate::app::models::ChatMessage,
    message_idx: usize,
    stream_generation: u64,
    show_reasoning_summary: bool,
) -> Task<Message> {
    desktop_chat_view::preparation_tasks::prepare_stream_message_ui_task(
        session_id,
        message,
        message_idx,
        stream_generation,
        show_reasoning_summary,
    )
    .map(ui_event)
}
pub(crate) fn prepare_session_ui_chunks_task(
    session_id: String,
    chat: crate::app::session::SharedChatMessages,
    chunk_starts: Vec<usize>,
    base_chunk_start: Option<usize>,
    show_reasoning_summary: bool,
) -> Task<Message> {
    desktop_chat_view::preparation_tasks::prepare_session_ui_chunks_task(
        session_id,
        chat,
        chunk_starts,
        base_chunk_start,
        show_reasoning_summary,
    )
    .map(ui_event)
}
#[cfg(test)]
#[path = "helpers_tests.rs"]
mod helpers_tests;

#[cfg(test)]
pub(crate) use desktop_workspace::project_message::gateway::GatewayFileContext;
