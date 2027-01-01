use super::ChatMessage;
use desktop_session::session_gateway;
use crate::app::{App, Message};
use iced::Task;

fn clear_question_modal(app: &mut App) {
    super::sync_confirmation_sidebar(app, |app| {
        app.session_state.question_modal_requests.clear();
        desktop_session::message::chat::stream::questions::clear_question_modal(
            &mut question_state(app),
        );
    });
}

fn apply_question_request(app: &mut App, requests: Vec<question_types::Request>) {
    super::sync_confirmation_sidebar(app, |app| {
        let active_session_id = app.session_state.active_session_id.clone();
        let mut queue = std::mem::take(&mut app.session_state.question_modal_requests);
        desktop_session::message::chat::stream::questions::apply_question_requests_with_queue(
            &mut question_state(app),
            &mut queue,
            requests,
            active_session_id.as_deref(),
        );
        app.session_state.question_modal_requests = queue;
    });
}

pub(super) fn focus_session_question(app: &mut App, session_id: &str) {
    let queue = app.session_state.question_modal_requests.clone();
    desktop_session::message::chat::stream::questions::select_question_for_session(
        &mut question_state(app),
        &queue,
        session_id,
    );
}

pub(super) fn poll_question_list_soon() -> Task<Message> {
    Task::batch([
        handle_question_poll_tick(),
        crate::app::message::after(
            std::time::Duration::from_millis(150),
            Message::Chat(Box::new(ChatMessage::QuestionPollTick)),
        ),
    ])
}

pub(super) fn handle_question_poll_tick() -> Task<Message> {
    Task::perform(async move { session_gateway::gateway_question_list_async(crate::app::config::gateway_client_endpoint()).await }, |res| {
        Message::Chat(Box::new(ChatMessage::QuestionListLoaded(res)))
    })
}

pub(super) fn handle_question_list_loaded(
    app: &mut App,
    res: Result<Vec<question_types::Request>, String>,
) -> Task<Message> {
    match res {
        Ok(requests) => apply_question_request(app, requests),
        Err(err) => {
            tracing::warn!(target: "vw_desktop", error = %err, "failed to load question list via gateway");
            clear_question_modal(app);
        }
    }
    Task::none()
}

pub(super) fn handle_question_option_toggled(
    app: &mut App,
    q_idx: usize,
    label: String,
) -> Task<Message> {
    desktop_session::message::chat::stream::questions::handle_question_option_toggled(
        &mut question_state(app),
        q_idx,
        label,
    );
    Task::none()
}

pub(super) fn handle_question_custom_changed(
    app: &mut App,
    q_idx: usize,
    value: String,
) -> Task<Message> {
    desktop_session::message::chat::stream::questions::handle_question_custom_changed(
        &mut question_state(app),
        q_idx,
        value,
    );
    Task::none()
}

pub(super) fn handle_question_submit(app: &mut App) -> Task<Message> {
    let call_id = app
        .session_state
        .question_modal_request
        .as_ref()
        .and_then(|req| req.tool.as_ref().map(|tool| tool.call_id.clone()));
    let prepared = super::sync_confirmation_sidebar(app, |app| {
        let active_session_id = app.session_state.active_session_id.clone();
        let mut queue = std::mem::take(&mut app.session_state.question_modal_requests);
        let result =
            desktop_session::message::chat::stream::questions::prepare_reply_with_queue(
                &mut question_state(app),
                &mut queue,
                active_session_id.as_deref(),
                |req, answers| {
                    req.mcp_form.as_ref().is_none_or(|form| {
                        crate::app::mcp_form::valid(form, answers)
                    })
                },
            );
        app.session_state.question_modal_requests = queue;
        if let Ok(Some((_, ref session_id, _))) = result {
            super::clear_session_question_tool_call(app, session_id, call_id.as_deref());
        }
        result
    });
    let (request_id, _session_id, answers) = match prepared {
        Ok(Some(reply)) => reply,
        Ok(None) => return Task::none(),
        Err(()) => {
            return app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "请检查 MCP 表单的必填字段、类型与取值范围",
                vec![],
            );
        }
    };
    Task::perform(
        async move { session_gateway::gateway_question_reply_async(crate::app::config::gateway_client_endpoint(), &request_id, answers).await },
        |res| Message::Chat(Box::new(ChatMessage::QuestionReplySubmitted(res))),
    )
}

pub(super) fn handle_question_reject(app: &mut App) -> Task<Message> {
    let call_id = app
        .session_state
        .question_modal_request
        .as_ref()
        .and_then(|req| req.tool.as_ref().map(|tool| tool.call_id.clone()));
    let Some((request_id, _session_id)) = super::sync_confirmation_sidebar(app, |app| {
        let active_session_id = app.session_state.active_session_id.clone();
        let mut queue = std::mem::take(&mut app.session_state.question_modal_requests);
        let rejected =
            desktop_session::message::chat::stream::questions::reject_request_with_queue(
                &mut question_state(app),
                &mut queue,
                active_session_id.as_deref(),
            );
        app.session_state.question_modal_requests = queue;
        if let Some((_, ref session_id)) = rejected {
            super::clear_session_question_tool_call(app, session_id, call_id.as_deref());
        }
        rejected
    }) else {
        return Task::none();
    };
    Task::perform(
        async move { session_gateway::gateway_question_reject_async(crate::app::config::gateway_client_endpoint(), &request_id).await },
        |res| Message::Chat(Box::new(ChatMessage::QuestionRejected(res))),
    )
}

pub(super) fn handle_question_reply_submitted(res: Result<(), String>) -> Task<Message> {
    if let Err(err) = res {
        tracing::warn!(target: "vw_desktop", error = %err, "failed to submit question reply via gateway");
    }
    handle_question_poll_tick()
}

pub(super) fn handle_question_rejected(res: Result<(), String>) -> Task<Message> {
    if let Err(err) = res {
        tracing::warn!(target: "vw_desktop", error = %err, "failed to reject question via gateway");
    }
    handle_question_poll_tick()
}
#[cfg(test)]
#[path = "questions_tests.rs"]
mod questions_tests;

fn question_state(
    app: &mut App,
) -> desktop_session::message::chat::stream::questions::QuestionState<'_> {
    desktop_session::message::chat::stream::questions::QuestionState {
        question_modal_request_id: &mut app.session_state.question_modal_request_id,
        question_modal_request: &mut app.session_state.question_modal_request,
        question_modal_answers: &mut app.session_state.question_modal_answers,
        question_modal_custom: &mut app.session_state.question_modal_custom,
    }
}
