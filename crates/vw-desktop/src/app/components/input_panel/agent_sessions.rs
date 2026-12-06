//! 运行中的子会话投影缓存。
use crate::app::App;
use crate::app::session::AgentChildSession;
use desktop_chat_input::input_panel::agent_sessions as shared;

pub(crate) fn cached_running_agent_sessions(app: &App) -> std::sync::Arc<Vec<AgentChildSession>> {
    let mut cached = app.session_ui_projection.agent_sessions.borrow_mut();
    let mut key = app.session_ui_projection.agent_session_key.borrow_mut();
    if key.0.as_deref() != app.session_state.active_session_id.as_deref() || key.1 != app.chat_view.chat.len() {
        cached.take();
        *key = (app.session_state.active_session_id.clone(), app.chat_view.chat.len());
    }
    cached.get_or_insert_with(|| std::sync::Arc::new(running_agent_sessions(app))).clone()
}

pub(crate) fn running_agent_sessions(app: &App) -> Vec<AgentChildSession> {
    shared::running_agent_sessions(app.session_state.active_session_id.as_deref(), &app.chat_view.chat,
        app.session_state.sessions.iter().chain(app.workspace_state.project_sessions.values().flatten()),
        &|id| app.cached_chat_messages(id),
        &|id| app.session_state.session_runtime_states.get(id).is_some_and(|r| r.request_lifecycle.is_requesting),
        &|id, raw| crate::app::i18n::other::session_title(app, id, raw))
}
