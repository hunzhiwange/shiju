use super::loading::{SharedChatMessages, shared_chat_messages};
use super::view_cache::{SessionViewCacheInsertResult, SessionViewSnapshot};
use super::{App, ChatSessionStep, HashMap};
#[cfg(test)]
use super::{ChatMessage, ChatRole};
use crate::app::state::SessionStepRawKey;
use serde_json::Value;

use desktop_session::session::cache;

impl App {
    pub(crate) fn insert_active_session_step_llm_raw(
        &mut self,
        key: SessionStepRawKey,
        raw: Value,
    ) {
        self.chat_view.active_session_view_state.insert_active_session_step_llm_raw(
            key,
            raw,
            crate::app::components::chat_panel::trajectory::project_trajectory,
        );
    }

    pub(crate) fn insert_missing_active_session_step_llm_raw(
        &mut self,
        raw: HashMap<SessionStepRawKey, Value>,
    ) {
        self.chat_view.active_session_view_state.insert_missing_active_session_step_llm_raw(
            raw,
            crate::app::components::chat_panel::trajectory::project_trajectory,
        );
    }

    pub(crate) fn stash_active_session_view(&mut self) {
        let files = std::mem::take(&mut self.session_state.files);
        let Some(session_id) = self.session_state.active_session_id.clone() else {
            let runtime = self.current_session_runtime_mut();
            if !files.is_empty() || !runtime.input_editor.text().is_empty() {
                runtime
                    .parked_input_files
                    .get_or_insert_with(Vec::new)
                    .extend(files);
            }
            return;
        };

        self.get_session_runtime_mut(&session_id).parked_input_files = Some(files);
        self.close_session_transient_ui();
        let has_cold_chat_fallback = self.session_state.session_chat_cache.contains_key(&session_id);
        let needs_local_history = self.current_session_runtime_ref().is_some_and(|runtime| {
            runtime.request_lifecycle.is_requesting || runtime.has_reopenable_draft()
        });
        if cache::needs_cold_fallback(
            needs_local_history,
            has_cold_chat_fallback,
        ) {
            self.store_session_chat_snapshot(
                session_id.clone(),
                shared_chat_messages(self.chat_view.chat.clone()),
                self.chat_view.chat_message_ids.clone(),
            );
        }
        let preparing_base = self.chat_view.active_session_view_state.ui_preparing
            && !self.chat_view.active_session_view_state.base_ready;
        let snapshot = SessionViewSnapshot::take_from(self);
        if preparing_base {
            self.session_state.active_session_id = None;
            return;
        }
        let message_count = snapshot.chat().len();

        match self.session_state.session_view_cache.insert(session_id.clone(), snapshot) {
            SessionViewCacheInsertResult::Inserted { evicted_session_ids } => {
                tracing::info!(
                    target: "vw_desktop",
                    session_id,
                    cache_hit = false,
                    message_count,
                    restore_source = "view_cache_stash",
                    evicted_sessions = evicted_session_ids.len(),
                    "stashed session view workset"
                );
            }
            SessionViewCacheInsertResult::RejectedOverCapacity { snapshot, estimated_bytes } => {
                snapshot.restore_into(self);
                if !has_cold_chat_fallback {
                    self.store_session_chat_snapshot(
                        session_id.clone(),
                        shared_chat_messages(self.chat_view.chat.clone()),
                        self.chat_view.chat_message_ids.clone(),
                    );
                }
                tracing::info!(
                    target: "vw_desktop",
                    session_id,
                    cache_hit = false,
                    message_count,
                    restore_source = "cold_chat_fallback",
                    estimated_bytes,
                    "session view workset exceeded hot cache capacity"
                );
            }
        }
        self.session_state.active_session_id = None;
    }

    pub(crate) fn close_session_transient_ui(&mut self) {
        self.session_state.input_popovers.close_recommendation_menus();
        self.session_state.input_popovers.set_media_shortcuts(false);
        self.session_state.input_popovers.employee_commands = false;
        self.chat_interaction.chat_think_hovered_idx = None;
        self.chat_interaction.chat_tool_file_hovered = None;
        self.chat_interaction.chat_tool_hovered_idx = None;
        self.chat_interaction.tool_detail_dialog = None;
        self.session_state.chat_context_menu.close();
        self.session_state.chat_reset_menu_idx = None;
        self.session_state.chat_fork_dialog = None;
        self.popover_visibility.knowledge = false;
        self.popover_visibility.session_tool_selector = false;
        self.popover_visibility.session_actions = false;
    }

    pub fn rebuild_active_session_message_meta(&mut self) {
        self.chat_view.active_session_view_state.rebuild_active_session_message_meta(&self.chat_view.chat);
    }

    #[cfg(test)]
    pub(crate) fn sync_active_session_user_question_index(&mut self) {
        self.chat_view.active_session_view_state.sync_active_session_user_question_index(&self.chat_view.chat);
    }

    pub(crate) fn refresh_active_session_tail_message_meta(&mut self, changed_idx: usize) {
        self.chat_view.active_session_view_state
            .refresh_active_session_tail_message_meta(changed_idx, &self.chat_view.chat);
    }

    #[cfg(test)]
    pub(crate) fn clear_active_session_steps(&mut self) {
        self.chat_view.active_session_view_state.clear_active_session_steps(
            crate::app::components::chat_panel::trajectory::project_trajectory,
        );
    }

    #[allow(dead_code)]
    pub(crate) fn replace_active_session_steps(&mut self, steps: Vec<ChatSessionStep>) {
        self.chat_view.active_session_view_state.replace_active_session_steps(
            steps,
            crate::app::components::chat_panel::trajectory::project_trajectory,
        );
    }

    #[cfg(test)]
    pub(crate) fn replace_active_session_calls(&mut self, calls: Vec<Value>) {
        self.chat_view.active_session_view_state.replace_active_session_calls(calls);
    }

    #[cfg(test)]
    pub(crate) fn replace_active_session_step_llm_raw(
        &mut self,
        raw: HashMap<SessionStepRawKey, Value>,
    ) {
        self.chat_view.active_session_view_state.replace_active_session_step_llm_raw(
            raw,
            crate::app::components::chat_panel::trajectory::project_trajectory,
        );
    }

    #[cfg(test)]
    pub(crate) fn replace_active_session_llm_raw_step_indices(
        &mut self,
        indices: Vec<SessionStepRawKey>,
    ) {
        self.chat_view.active_session_view_state.replace_active_session_llm_raw_step_indices(indices);
    }

    pub(crate) fn upsert_active_session_step(&mut self, step: ChatSessionStep) {
        self.chat_view.active_session_view_state.upsert_active_session_step(
            step,
            crate::app::components::chat_panel::trajectory::project_trajectory,
        );
    }

    pub fn sync_active_session_from_chat(&mut self) {
        let updated_ms = self.session_state.active_session_id
            .as_deref()
            .and_then(|id| self.session_state.sessions.iter().find(|s| s.id == id))
            .map(|s| s.time.updated);
        self.chat_view.active_session_view_state.sync_from_chat(&self.chat_view.chat, updated_ms);
    }

    pub(crate) fn store_active_session_chat(&mut self) {
        let Some(id) = self.session_state.active_session_id.clone() else {
            return;
        };
        cache::store_snapshot(
            Some(id.as_str()),
            id.clone(),
            std::sync::Arc::from(self.chat_view.chat.clone()),
            self.chat_view.chat_message_ids.clone(),
            &mut self.session_state.session_chat_cache,
            &mut self.session_state.session_chat_message_id_cache,
            &mut self.session_state.session_view_cache,
        );
    }

    pub fn cache_active_session_chat(&mut self) {
        cache::cache_active_snapshot(
            self.session_state.active_session_id.as_deref(),
            &self.chat_view.chat,
            &self.chat_view.chat_message_ids,
            &self.session_state.session_runtime_states,
            &mut self.session_state.session_chat_cache,
            &mut self.session_state.session_chat_message_id_cache,
            &mut self.session_state.session_view_cache,
        );
    }

    pub fn prune_inactive_session_chat_cache(&mut self) {
        cache::prune_runtime_snapshots(
            &self.session_state.session_runtime_states,
            &mut self.session_state.session_chat_cache,
            &mut self.session_state.session_chat_message_id_cache,
        );
    }

    pub fn restore_chat_for_session(&mut self, session_id: &str) {
        let hit = cache::restore_snapshot(
            self.session_state.session_chat_cache.get(session_id),
            self.session_state.session_chat_message_id_cache.get(session_id),
            &mut self.chat_view.chat,
            &mut self.chat_view.chat_message_ids,
        );
        if hit {
            tracing::info!(
                target: "vw_desktop",
                session_id,
                cached_messages = self.chat_view.chat.len(),
                "restored session chat from local cache"
            );
        } else {
            tracing::warn!(
                target: "vw_desktop",
                session_id,
                "no cached chat found for session, clearing active chat"
            );
        }
    }

    pub(crate) fn chat_file_directory(&self) -> Option<&str> {
        self.session_state.active_session_id.as_deref()
            .and_then(|id| cache::session_directory(
                id,
                &self.session_state.sessions,
                &self.workspace_state.project_sessions,
                &self.session_state.session_runtime_states,
            ))
            .filter(|directory| !directory.is_empty())
            .or(self.navigation_tabs.project_path.as_deref())
    }

    pub(crate) fn known_session_directory(&self, session_id: &str) -> Option<String> {
        cache::known_session_directory(
            session_id,
            &self.session_state.sessions,
            &self.workspace_state.project_sessions,
            &self.session_state.session_runtime_states,
        )
    }

    pub(crate) fn cached_chat_messages(&self, session_id: &str) -> Option<SharedChatMessages> {
        self.session_state.session_chat_cache.get(session_id).cloned()
    }

    pub(crate) fn cached_first_user_title(&self, session_id: &str) -> Option<String> {
        let messages = self.session_state.session_chat_cache.get(session_id)?;
        messages
            .iter()
            .filter(|message| message.role == crate::app::models::ChatRole::User)
            .find_map(|message| {
                let (text, _) = desktop_chat_input::input_panel::attachment::parse_attachment_markers(
                    &message.content,
                );
                let line = session_text::initial_title_from_content(&text)?;
                Some(desktop_workspace::views::project::utils::truncate_display_width(line, 120))
            })
    }

    pub(crate) fn cached_chat_message_ids(&self, session_id: &str) -> Option<Vec<Option<String>>> {
        self.session_state.session_chat_message_id_cache.get(session_id).cloned()
    }

    pub(crate) fn mark_session_history_reset_boundary(
        &mut self,
        session_id: String,
        retained_message_ids: Vec<Option<String>>,
    ) {
        self.session_state.session_history_reset_boundaries.insert(session_id, retained_message_ids);
    }

    pub(crate) fn session_history_reset_boundary(
        &self,
        session_id: &str,
    ) -> Option<&[Option<String>]> {
        self.session_state.session_history_reset_boundaries.get(session_id).map(Vec::as_slice)
    }

    pub(crate) fn active_shared_chat_messages(&self) -> SharedChatMessages {
        let cached =
            self.session_state.active_session_id.as_deref().and_then(|id| self.session_state.session_chat_cache.get(id));
        cache::active_shared_messages(cached, &self.chat_view.chat)
    }

    pub(crate) fn store_session_chat_snapshot(
        &mut self,
        session_id: String,
        chat: SharedChatMessages,
        message_ids: Vec<Option<String>>,
    ) {
        let invalidated_view_cache = cache::store_snapshot(
            self.session_state.active_session_id.as_deref(),
            session_id.clone(),
            chat,
            message_ids,
            &mut self.session_state.session_chat_cache,
            &mut self.session_state.session_chat_message_id_cache,
            &mut self.session_state.session_view_cache,
        );
        if invalidated_view_cache {
            tracing::info!(
                target: "vw_desktop",
                session_id,
                message_count = self.session_state.session_chat_cache
                    .get(&session_id)
                    .map_or(0, |messages| messages.len()),

                branch = "background_snapshot_changed",
                "invalidated stale session view cache"
            );
        }
    }
}

#[cfg(test)]
#[path = "active_tests.rs"]
mod active_tests;
