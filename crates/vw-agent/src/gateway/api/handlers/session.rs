mod acp_options;
mod archived_delete;
pub(crate) mod collaboration;
mod collaboration_history;
#[cfg(test)]
mod collaboration_stream_tests;
mod mcp_tools;
mod message_ops;
mod raw_commit;
mod session_ops;
#[cfg(test)]
pub(crate) use session_ops::session_ops_tests::state as test_state;
mod shared;
pub(crate) mod stream;
mod ui_ops;

use axum::Router;
use axum::middleware::from_fn;
use axum::routing::{get, patch, post};
use gateway_session::native_ui::session_tenant_scope;

use crate::app::agent::gateway::AppState;
use message_ops::{
    session_message_get, session_message_list, session_message_part_delete,
    session_message_part_patch,
};
use session_ops::{
    session_children, session_diff, session_fork, session_reset, session_summarize,
    session_title_generate, session_todo_get, session_todo_put, ui_session_create,
    ui_session_delete, ui_session_get, ui_session_list, ui_session_patch, ui_session_status,
};
#[path = "session/employee_account.rs"]
pub(crate) mod employee_account;
use gateway_session::ui_ops::{
    session_archived_get, session_archived_put, session_path_get, session_scope_get,
    session_scope_put, session_step_llm_raw_get, session_ui_get, session_ui_get_any,
    session_ui_get_without_raw, session_ui_message_delta, session_ui_messages,
    session_ui_preview_meta, session_ui_previews, session_ui_save_request, session_ui_summary,
};
use stream::{chat_stream, chat_stream_stop};

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .merge(collaboration::router())
        .route(
            "/acp-model-source/{agent}",
            get(acp_options::source_capabilities).post(acp_options::validate_source),
        )
        .route("/acp-native-draft", post(acp_options::draft))
        .route("/chat/stream", post(chat_stream))
        .route("/chat/employee-account/revoke", post(employee_account::revoke_account))
        .route("/chat/stream/{request_id}/stop", post(chat_stream_stop))
        .route("/session", get(ui_session_list).post(ui_session_create))
        .route("/session/status", get(ui_session_status))
        .route("/session/mcp-tools", get(mcp_tools::list))
        .route("/session/{session_id}/acp-options", get(acp_options::get).put(acp_options::set))
        .route(
            "/session/{session_id}/acp-model-source",
            axum::routing::put(acp_options::set_source),
        )
        .route(
            "/session/{session_id}",
            get(ui_session_get).patch(ui_session_patch).delete(ui_session_delete),
        )
        .route("/session/{session_id}/children", get(session_children))
        .route(
            "/session/{session_id}/subagents",
            get(gateway_session::subagents::list::<message_ops::Host>),
        )
        .route(
            "/session/{session_id}/subagents/{child_id}",
            get(gateway_session::subagents::get::<message_ops::Host>),
        )
        .route(
            "/session/{session_id}/subagents/{child_id}/messages",
            get(gateway_session::subagents::messages::<message_ops::Host>),
        )
        .route(
            "/session/{session_id}/subagents/{child_id}/history",
            get(gateway_session::subagents::history::<message_ops::Host>),
        )
        .route(
            "/session/{session_id}/subagents/{child_id}/stream",
            get(gateway_session::subagents::stream::<message_ops::Host>),
        )
        .route(
            "/session/{session_id}/subagents/{child_id}/followup",
            post(gateway_session::subagents::followup::<message_ops::Host>),
        )
        .route(
            "/session/{session_id}/subagents/{child_id}/interrupt",
            post(gateway_session::subagents::interrupt::<message_ops::Host>),
        )
        .route("/session/{session_id}/archived", axum::routing::delete(archived_delete::delete))
        .route(
            "/session/{session_id}/full-access",
            axum::routing::put(session_ops::session_full_access_put),
        )
        .route("/session/{session_id}/todo", get(session_todo_get).put(session_todo_put))
        .route("/session/{session_id}/fork", post(session_fork))
        .route("/session/{session_id}/reset", post(session_reset))
        .route("/session/{session_id}/diff", get(session_diff))
        .route(
            "/session/{session_id}/changes/summary",
            get(gateway_session::session_ops::session_change_summary::<message_ops::Host>),
        )
        .route(
            "/session/{session_id}/changes/details",
            get(gateway_session::session_ops::session_change_details::<message_ops::Host>),
        )
        .route("/session/{session_id}/summarize", post(session_summarize))
        .route("/session/{session_id}/message", get(session_message_list))
        .route("/session/{session_id}/message/{message_id}", get(session_message_get))
        .route(
            "/session/{session_id}/message/{message_id}/part/{part_id}",
            patch(session_message_part_patch).delete(session_message_part_delete),
        )
        .route("/session/ui-previews", get(session_ui_previews::<ui_ops::Host>))
        .route(
            "/session/archived",
            get(session_archived_get::<ui_ops::Host>).put(session_archived_put::<ui_ops::Host>),
        )
        .route(
            "/session/scope",
            get(session_scope_get::<ui_ops::Host>).put(session_scope_put::<ui_ops::Host>),
        )
        .route(
            "/session/{session_id}/ui",
            get(session_ui_get::<ui_ops::Host>).put(session_ui_save_request::<ui_ops::Host>),
        )
        .route("/session/{session_id}/ui/summary", get(session_ui_summary::<ui_ops::Host>))
        .route(
            "/session/{session_id}/ui/messages",
            get(session_ui_messages::<ui_ops::Host>)
                .patch(session_ui_message_delta::<ui_ops::Host>),
        )
        .route(
            "/session/{session_id}/ui/without-raw",
            get(session_ui_get_without_raw::<ui_ops::Host>),
        )
        .route(
            "/session/{session_id}/turn/{turn_id}/step/{step_index}/llm-raw",
            get(session_step_llm_raw_get::<ui_ops::Host>),
        )
        .route("/session/{session_id}/preview", get(session_ui_preview_meta::<ui_ops::Host>))
        .route("/session/{session_id}/path", get(session_path_get::<ui_ops::Host>))
        .route("/session/{session_id}/any", get(session_ui_get_any::<ui_ops::Host>))
        .route("/session/{session_id}/title", post(session_title_generate))
        .layer(from_fn(session_tenant_scope))
        .layer(from_fn(crate::gateway::user_scope::session_user))
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "session/agent_profile_acceptance_tests.rs"]
mod agent_profile_acceptance_tests;

#[cfg(all(test, unix))]
#[path = "session/fork_acceptance_tests.rs"]
mod fork_acceptance_tests;

#[cfg(test)]
#[path = "session/acp_source_tests.rs"]
mod acp_source_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "session/acp_native_execution_tests.rs"]
mod acp_native_execution_tests;

#[cfg(test)]
#[path = "session/archived_delete_tests.rs"]
mod archived_delete_tests;

#[cfg(test)]
#[path = "session/stream_acceptance_host.rs"]
mod stream_acceptance_host;

#[cfg(test)]
#[path = "session/employee_acp_tests.rs"]
mod employee_acp_tests;
