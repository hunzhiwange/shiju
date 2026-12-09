//! 会话加载的桌面状态重置与消息映射。
use super::{App, ChatMessage, ChatSession, ChatSessionStep, PreparedChatUiChunk, TokenUsage};
pub use desktop_session::session::loading::{
    SharedChatMessages, build_session_previews, prepare_timeline_page, session_content_signature,
    session_usage, shared_chat_messages,
};
pub type PreparedSessionOpen =
    desktop_session::session::loading::PreparedSessionOpen<PreparedChatUiChunk>;
fn prepare_base(messages: &[ChatMessage], show_reasoning_summary: bool) -> PreparedChatUiChunk {
    #[cfg(test)]
    desktop_chat_view::performance::record_initial_load(
        messages.len(),
        messages.iter().map(|m| m.content.len()).sum(),
    );
    desktop_chat_view::chat_ui::prepare_initial_session_chunk(messages, show_reasoning_summary)
}
pub fn prepare_session_open(
    session_id: String,
    messages: Vec<ChatMessage>,
    message_ids: Vec<Option<String>>,
    usage: TokenUsage,
    steps: Vec<ChatSessionStep>,
    calls: Vec<serde_json::Value>,
    updated_ms: u64,
    session_model: Option<String>,
    show_reasoning_summary: bool,
) -> PreparedSessionOpen {
    desktop_session::session::loading::prepare_session_open(
        session_id,
        messages,
        message_ids,
        usage,
        steps,
        calls,
        updated_ms,
        session_model,
        |messages| prepare_base(messages, show_reasoning_summary),
    )
}
pub fn prepare_bounded_session_open(
    summary: vw_api_session::GatewaySessionUiSummary,
    page: vw_api_session::GatewaySessionMessagePage<session_ui_types::SessionMessageRecord>,
    show_reasoning_summary: bool,
) -> PreparedSessionOpen {
    desktop_session::session::loading::prepare_bounded_session_open(summary, page, |messages| {
        prepare_base(messages, show_reasoning_summary)
    })
}
pub fn prepare_session_open_from_ui_store(
    session: ChatSession,
    show_reasoning_summary: bool,
) -> PreparedSessionOpen {
    desktop_session::session::loading::prepare_session_open_from_ui_store(session, |messages| {
        prepare_base(messages, show_reasoning_summary)
    })
}
impl App {
    pub fn reload_sessions_for_project(
        &mut self,
        path: Option<String>,
    ) -> iced::Task<crate::app::Message> {
        self.reload_project_sessions(path, self.workspace_state.project_id.clone(), None)
    }

    pub(crate) fn reload_sessions_for_tab(
        &mut self,
        path: Option<String>,
        restore_tab_at_generation: Option<u64>,
    ) -> iced::Task<crate::app::Message> {
        // The workspace project ID may still belong to the tab we just left.
        self.reload_project_sessions(path, None, restore_tab_at_generation)
    }

    fn reload_project_sessions(
        &mut self,
        path: Option<String>,
        project_id: Option<String>,
        restore_tab_at_generation: Option<u64>,
    ) -> iced::Task<crate::app::Message> {
        self.session_state.archived_session_ids.clear();
        self.session_state.sessions.clear();
        self.session_state.input_popovers.close_recommendation_menus();
        self.cache_active_session_chat();
        self.session_state.active_session_id = None;
        self.session_state.paged_chat_timeline = None;
        self.current_session_runtime_mut().draft = None;
        self.chat_view.chat.clear();
        self.chat_view.chat_message_ids.clear();
        self.chat_view.usage = TokenUsage::default();
        self.invalidate_chat_ui_state();

        if let Some(project_path) = path.as_ref() {
            self.workspace_state.project_sessions_loading.insert(project_path.clone());
        }
        let path_clone = path.clone();
        let gateway_user_generation = self.session_state.gateway_user_generation;
        let endpoint = crate::app::config::gateway_client_endpoint();

        iced::Task::perform(
            async move {
                desktop_session::session::loading::load_project_sessions(
                    endpoint, path_clone, project_id,
                )
                .await
            },
            move |res: Result<
                (
                    Vec<session_info::Info>,
                    std::collections::HashMap<String, String>,
                    std::collections::HashSet<String>,
                ),
                anyhow::Error,
            >| match res {
                Ok((sessions, previews, archived_session_ids)) => crate::app::Message::Project(
                    crate::app::message::project::ProjectMessage::SessionBootstrapLoaded {
                        gateway_user_generation,
                        restore_tab_at_generation,
                        project_path: path.clone(),
                        result: Ok(sessions),
                        previews,
                        archived_session_ids,
                    },
                ),
                Err(err) => crate::app::Message::Project(
                    crate::app::message::project::ProjectMessage::SessionBootstrapLoaded {
                        gateway_user_generation,
                        restore_tab_at_generation,
                        project_path: path,
                        result: Err(err.to_string()),
                        previews: std::collections::HashMap::new(),
                        archived_session_ids: std::collections::HashSet::new(),
                    },
                ),
            },
        )
    }

    pub fn rebuild_session_previews(&mut self) -> iced::Task<crate::app::Message> {
        #[cfg(target_arch = "wasm32")]
        {
            return iced::Task::perform(
                async move {
                    let scope =
                        desktop_session::session_gateway::gateway_current_session_scope_async(crate::app::config::gateway_client_endpoint()).await?;
                    desktop_session::session_gateway::gateway_load_sessions_scoped_async(crate::app::config::gateway_client_endpoint(),
                        scope.as_deref(),
                    )
                    .await
                },
                crate::app::Message::SessionPreviewsLoaded,
            );
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            let scope = desktop_session::session_gateway::gateway_current_session_scope(crate::app::config::gateway_client_endpoint());
            self.session_state.session_previews.extend(build_session_previews(
                desktop_session::session_gateway::gateway_load_sessions_scoped(crate::app::config::gateway_client_endpoint(), scope.as_deref()),
            ));
            iced::Task::none()
        }
    }
}

#[cfg(test)]
#[path = "loading_tests.rs"]
mod loading_tests;
