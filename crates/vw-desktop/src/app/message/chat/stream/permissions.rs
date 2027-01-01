use super::ChatMessage;
use desktop_session::session_gateway;
use crate::app::{App, Message};
pub(super) use desktop_session::message::chat::stream::permissions::split_auto_approved_permission_requests;
use iced::Task;
use {
    gateway_interaction::PendingPermissionReplyDto,
    gateway_interaction::PendingPermissionRequestDto,
};

fn permission_directory(app: &App) -> Option<String> {
    app.session_state.active_session_id
        .as_deref()
        .and_then(|session_id| app.known_session_directory(session_id))
        .filter(|directory| !directory.trim().is_empty())
        .or_else(|| {
            app.navigation_tabs
                .project_path
                .clone()
                .filter(|directory| !directory.trim().is_empty())
        })
}

fn clear_permission_modal(app: &mut App) {
    super::sync_confirmation_sidebar(app, |app| {
        desktop_session::message::chat::stream::permissions::clear_permission_modal(
            &mut permission_state(app),
        );
    });
}

fn request_directory(app: &App, session_id: &str) -> Option<String> {
    app.known_session_directory(session_id)
        .filter(|directory| !directory.trim().is_empty())
}

fn submit_permission_replies_scoped(
    requests: Vec<(String, Option<String>)>,
    reply: PendingPermissionReplyDto,
) -> Task<Message> {
    if requests.is_empty() {
        return Task::none();
    }

    Task::perform(
        async move {
            let endpoint = crate::app::config::gateway_client_endpoint();
            for (request_id, directory) in requests {
                session_gateway::gateway_permission_reply_async(
                    endpoint.clone(),
                    &request_id,
                    reply,
                    directory.as_deref(),
                )
                .await?;
            }
            Ok(())
        },
        |res| Message::Chat(Box::new(ChatMessage::PermissionReplySubmitted(res))),
    )
}

fn current_full_access_session_id(app: &App) -> Option<&str> {
    app.current_session_runtime_ref()
        .filter(|runtime| runtime.full_access_enabled)
        .and_then(|_| app.session_state.active_session_id.as_deref())
}

fn submit_permission_replies(
    request_ids: Vec<String>,
    reply: PendingPermissionReplyDto,
    directory: Option<String>,
) -> Task<Message> {
    if request_ids.is_empty() {
        return Task::none();
    }

    Task::perform(
        async move {
            for request_id in request_ids {
                session_gateway::gateway_permission_reply_async(crate::app::config::gateway_client_endpoint(),
                    &request_id,
                    reply,
                    directory.as_deref(),
                )
                .await?;
            }
            Ok(())
        },
        |res| Message::Chat(Box::new(ChatMessage::PermissionReplySubmitted(res))),
    )
}

fn apply_current_permission_request(app: &mut App, request_id: Option<String>) {
    desktop_session::message::chat::stream::permissions::apply_current_permission_request(
        &mut permission_state(app),
        request_id,
    );
}

fn apply_permission_request(app: &mut App, requests: Vec<PendingPermissionRequestDto>) {
    super::sync_confirmation_sidebar(app, |app| {
        desktop_session::message::chat::stream::permissions::apply_permission_request(
            &mut permission_state(app),
            requests,
        );
    });
}

pub(super) fn focus_session_permission(app: &mut App, session_id: &str) {
    desktop_session::message::chat::stream::permissions::select_permission_for_session(
        &mut permission_state(app),
        session_id,
    );
}

pub(super) fn handle_permission_poll_tick(_app: &App) -> Task<Message> {
    Task::perform(
        async move {
            session_gateway::gateway_permission_list_owned_async(
                crate::app::config::gateway_client_endpoint(),
                None,
            )
            .await
        },
        |res| Message::Chat(Box::new(ChatMessage::PermissionListLoaded(res))),
    )
}

pub(super) fn handle_permission_list_loaded(
    app: &mut App,
    res: Result<Vec<PendingPermissionRequestDto>, String>,
) -> Task<Message> {
    match res {
        Ok(requests) => {
            let directory = permission_directory(app);
            let (requests, auto_approve_request_ids) = split_auto_approved_permission_requests(
                current_full_access_session_id(app),
                requests,
            );
            apply_permission_request(app, requests);
            if !auto_approve_request_ids.is_empty() {
                return submit_permission_replies(
                    auto_approve_request_ids,
                    PendingPermissionReplyDto::Once,
                    directory,
                );
            }
        }
        Err(err) => {
            tracing::warn!(target: "vw_desktop", error = %err, "failed to load permission list via gateway");
            clear_permission_modal(app);
        }
    }
    Task::none()
}

pub(super) fn handle_permission_select_request(app: &mut App, request_id: String) -> Task<Message> {
    apply_current_permission_request(app, Some(request_id));
    Task::none()
}

pub(super) fn handle_toggle_full_access_permission(app: &mut App) -> Task<Message> {
    let session_id = app.session_state.active_session_id.clone();
    let directory = permission_directory(app);
    let (full_access_enabled, should_rebuild, saved_session) = {
        let runtime = app.current_session_runtime_mut();
        let saved_session = session_id.clone().filter(|_| runtime.draft.is_none());
        let draft = runtime.draft.is_some();
        let requesting = runtime.request_lifecycle.is_requesting;
        let Some(_) = desktop_session::message::chat::stream::permissions::toggle_full_access(
            &mut desktop_session::message::chat::stream::permissions::FullAccessState {
                enabled: &mut runtime.full_access_enabled,
                overridden: &mut runtime.full_access_overridden,
            },
            &mut runtime.full_access_initialized,
            &mut runtime.full_access_saving,
            draft,
            requesting,
            saved_session.is_some(),
        ) else {
            return Task::none();
        };
        runtime.acp_options_state.options.access_status = None;
        (runtime.full_access_enabled, runtime.acp_agent.is_some(), saved_session)
    };
    if should_rebuild && let Some(session_id) = session_id {
        app.mark_session_acp_rebuild_required(&session_id);
    }
    let remember = if should_rebuild {
        Task::none()
    } else {
        app.session_state.last_llm_full_access = Some(full_access_enabled);
        if saved_session.is_some() {
            app.reset_draft_full_access();
        }
        app.save_desktop_preference("last_llm_full_access", serde_json::json!(full_access_enabled))
    };
    let save = saved_session.map_or_else(Task::none, |session_id| {
        let target = session_id.clone();
        let client = crate::app::gateway_client();
        let directory = directory.clone();
        Task::perform(
            async move {
                gateway_session::GatewaySessionClient::new(client?.transport().clone())
                    .session_set_full_access(&target, directory.as_deref(), full_access_enabled)
                    .await
            },
            move |result| {
                Message::Chat(Box::new(ChatMessage::SessionFullAccessSaved {
                    session_id: session_id.clone(),
                    previous: !full_access_enabled,
                    result,
                }))
            },
        )
    });
    if !full_access_enabled {
        return Task::batch([remember, save]);
    }

    let (remaining_requests, auto_approve_request_ids) = split_auto_approved_permission_requests(
        app.session_state.active_session_id.as_deref(),
        std::mem::take(&mut app.session_state.permission_modal_requests),
    );
    apply_permission_request(app, remaining_requests);
    let replies = submit_permission_replies(
        auto_approve_request_ids,
        PendingPermissionReplyDto::Once,
        directory,
    );
    Task::batch([remember, save, replies])
}

pub(super) fn handle_full_access_saved(
    app: &mut App,
    session_id: &str,
    previous: bool,
    result: Result<bool, String>,
) -> Task<Message> {
    let Some(runtime) = app.session_state.session_runtime_states.get_mut(session_id) else {
        return Task::none();
    };
    desktop_session::message::chat::stream::permissions::settle_full_access(
        &mut runtime.full_access_enabled,
        &mut runtime.full_access_saving,
        &mut runtime.full_access_save_failed,
        previous,
        &result,
    );
    match result {
        Ok(_) => super::start_next(app, session_id),
        Err(error) => app.show_localized_toast(crate::app::state::ToastKind::Error, "保存会话权限失败：%s", vec![error.into()]),
    }
}

pub(super) fn handle_permission_approve_once(app: &mut App) -> Task<Message> {
    submit_permission_reply(app, PendingPermissionReplyDto::Once)
}

pub(super) fn handle_permission_approve_always(app: &mut App) -> Task<Message> {
    submit_permission_reply(app, PendingPermissionReplyDto::Always)
}

pub(super) fn handle_permission_approve_all_always(app: &mut App) -> Task<Message> {
    let scoped_requests: Vec<(String, Option<String>)> = app
        .session_state
        .permission_modal_requests
        .iter()
        .map(|req| (req.id.clone(), request_directory(app, &req.session_id)))
        .collect();
    let _ = super::sync_confirmation_sidebar(app, |app| {
        desktop_session::message::chat::stream::permissions::take_all_requests(
            &mut permission_state(app),
        )
    });
    submit_permission_replies_scoped(scoped_requests, PendingPermissionReplyDto::Always)
}

pub(super) fn handle_permission_reject(app: &mut App) -> Task<Message> {
    submit_permission_reply(app, PendingPermissionReplyDto::Reject)
}

pub(super) fn handle_permission_reply_submitted(
    app: &App,
    res: Result<(), String>,
) -> Task<Message> {
    if let Err(err) = res {
        tracing::warn!(target: "vw_desktop", error = %err, "failed to submit permission reply via gateway");
    }
    handle_permission_poll_tick(app)
}

fn submit_permission_reply(app: &mut App, reply: PendingPermissionReplyDto) -> Task<Message> {
    let directory = app
        .session_state
        .permission_modal_request
        .as_ref()
        .and_then(|req| request_directory(app, &req.session_id));
    let Some(request_id) = super::sync_confirmation_sidebar(app, |app| {
        desktop_session::message::chat::stream::permissions::take_selected_request(
            &mut permission_state(app),
        )
    }) else {
        return Task::none();
    };
    submit_permission_replies_scoped(vec![(request_id, directory)], reply)
}
#[cfg(test)]
#[path = "permissions_tests.rs"]
mod permissions_tests;

fn permission_state(
    app: &mut App,
) -> desktop_session::message::chat::stream::permissions::PermissionState<'_> {
    desktop_session::message::chat::stream::permissions::PermissionState {
        permission_modal_request_id: &mut app.session_state.permission_modal_request_id,
        permission_modal_request: &mut app.session_state.permission_modal_request,
        permission_modal_requests: &mut app.session_state.permission_modal_requests,
    }
}
