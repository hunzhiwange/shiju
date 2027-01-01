use iced::Theme;
use std::time::Duration;

use super::App;
use crate::app::message::NotificationMessage;
use crate::app::state::ToastKind;

impl App {
    pub(crate) fn is_chat_fullscreen(&self) -> bool {
        self.navigation_mode.workspace_mode.chat_fullscreen(
            self.chat_interaction.chat_panel_fullscreen,
            self.navigation_workspace.work_chat_fullscreen,
        )
    }

    pub(crate) fn is_chat_half_fullscreen(&self) -> bool {
        self.navigation_mode.workspace_mode.chat_fullscreen(
            self.chat_interaction.chat_panel_half_fullscreen,
            self.navigation_workspace.work_chat_half_fullscreen,
        )
    }

    fn normalize_file_search_query(query: &str) -> String {
        desktop_session::message::chat::input::file_search::normalize_file_search_query(query)
    }

    #[cfg(test)]
    pub(crate) fn is_diff_file_expanded(&self, path: &str) -> bool {
        desktop_git_ui::message_git::diff::is_diff_file_expanded(&self.git.expanded_files_set, path)
    }

    #[allow(dead_code)]
    pub(crate) fn toggle_diff_file_expanded(&mut self, path: String) {
        desktop_git_ui::message_git::diff::toggle_diff_file_expanded(
            &mut self.git.expanded_files,
            &mut self.git.expanded_files_set,
            path,
        )
    }

    #[cfg(test)]
    pub(crate) fn ensure_diff_file_expanded(&mut self, path: String) {
        desktop_git_ui::message_git::diff::ensure_diff_file_expanded(
            &mut self.git.expanded_files_set,
            &mut self.git.expanded_files,
            path,
        )
    }

    #[allow(dead_code)]
    pub(crate) fn replace_expanded_files(&mut self, files: Vec<String>) {
        desktop_git_ui::message_git::diff::replace_expanded_files(
            &mut self.git.expanded_files,
            &mut self.git.expanded_files_set,
            files,
        )
    }

    pub(crate) fn clear_expanded_files(&mut self) {
        desktop_git_ui::message_git::diff::clear_expanded_files(
            &mut self.git.expanded_files,
            &mut self.git.expanded_files_set,
        )
    }

    #[cfg(test)]
    pub(crate) fn set_single_expanded_file(&mut self, path: String) {
        desktop_git_ui::message_git::diff::set_single_expanded_file(
            &mut self.git.expanded_files,
            &mut self.git.expanded_files_set,
            path,
        )
    }

    #[cfg(test)]
    pub(crate) fn is_file_tree_dir_expanded(&self, path: &str) -> bool {
        self.workspace_state.file_tree_expanded_set.contains(path)
    }

    pub(crate) fn toggle_file_tree_dir_expanded(&mut self, path: String) {
        if path.starts_with("chg:") {
            if self.workspace_state.file_tree_expanded_set.contains(&path) {
                self.file_manager.collapsed_change_dirs.insert(path.clone());
            } else {
                self.file_manager.collapsed_change_dirs.remove(&path);
            }
        }
        desktop_file_tree::state::toggle_file_tree_dir_expanded(
            &mut self.workspace_state.file_tree_expanded,
            &mut self.workspace_state.file_tree_expanded_set,
            path,
        );
        self.workspace_state.bump_file_tree_expanded_revision();
    }

    pub(crate) fn ensure_file_tree_dir_expanded(&mut self, path: String) {
        desktop_file_tree::state::ensure_file_tree_dir_expanded(
            &mut self.workspace_state.file_tree_expanded,
            &mut self.workspace_state.file_tree_expanded_set,
            path,
        );
        self.workspace_state.bump_file_tree_expanded_revision();
    }

    pub(crate) fn expand_change_dirs_by_default(&mut self) {
        let keys = crate::app::components::file_tree::change_list_expand_keys(
            self.git.git_changed_files.iter().map(String::as_str),
        );
        for key in keys {
            if !self.file_manager.collapsed_change_dirs.contains(&key) {
                self.ensure_file_tree_dir_expanded(key);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn workbench_title(&self, nav: &desktop_navigation::panel::tabs::State) -> Option<String> {
        if nav.screen != crate::app::Screen::GitWorkbench {
            return None;
        }
        let tab = crate::app::git_workbench::Tab::from_id(nav.active_tab_id.as_deref()?)?;
        let i18n = desktop_i18n::I18n::new(self.general_settings.desktop_locale);
        Some(format!("{} - {}", i18n.__("识矩"), i18n.__(tab.title())))
    }

    fn main_tab_window_title(&self, nav: &desktop_navigation::panel::tabs::State) -> Option<String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(title) = self.workbench_title(nav) {
            return Some(title);
        }
        crate::app::resource_tabs::main_tab_window_title(self, nav)
    }

    pub fn title(&self) -> String {
        if let Some(title) = self.main_tab_window_title(&self.navigation_tabs) {
            return title;
        }
        desktop_navigation::window_lifecycle::title(
            self.navigation_tabs.screen,
            self.general_settings.desktop_locale,
        )
    }

    pub(crate) fn session_display_title(&self, session_id: &str) -> Option<String> {
        self.session_state
            .sessions
            .iter()
            .chain(self.workspace_state.project_sessions.values().flatten())
            .find(|session| session.id == session_id)
            .map(|session| {
                crate::app::i18n::other::session_title(self, &session.id, &session.title)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|title| !title.is_empty())
    }

    pub fn dock_window_title(&self) -> String {
        if let Some(title) = self.main_tab_window_title(&self.navigation_tabs) {
            return title;
        }
        let session_title = self
            .session_state
            .active_session_id
            .as_deref()
            .and_then(|id| self.session_display_title(id));
        desktop_navigation::window_lifecycle::window_title(
            self.navigation_tabs.screen,
            self.general_settings.desktop_locale,
            self.navigation_tabs.project_path.as_deref(),
            session_title.as_deref(),
        )
    }

    pub fn title_for_window(&self, window: iced::window::Id) -> String {
        if crate::app::resource_tabs::memos::owns_window(self, window) {
            return desktop_i18n::I18n::new(self.general_settings.desktop_locale)
                .__("备忘录")
                .to_owned();
        }
        if crate::app::resource_tabs::stickies::owns_window(self, window) {
            return desktop_i18n::I18n::new(self.general_settings.desktop_locale)
                .__("便签")
                .to_owned();
        }
        if self.task_pet_window_id == Some(window) {
            return desktop_i18n::I18n::new(self.general_settings.desktop_locale)
                .__("VibeWindow 伙伴")
                .to_owned();
        }
        if let Some(snapshot) = self.window_snapshot(window) {
            if let Some(title) = self.main_tab_window_title(snapshot.navigation_tabs) {
                return title;
            }
            let session_title =
                snapshot.active_session_id.and_then(|id| self.session_display_title(id));
            return desktop_navigation::window_lifecycle::window_title(
                snapshot.screen,
                self.general_settings.desktop_locale,
                snapshot.project_path,
                session_title.as_deref(),
            );
        }
        self.title()
    }

    pub(crate) fn current_file_index(&self) -> &[String] {
        self.workspace_state.current_file_index(self.navigation_tabs.project_path.as_deref())
    }

    pub(crate) fn current_file_tree_model(
        &self,
    ) -> Option<&crate::app::components::file_tree::model::FileTreeNode> {
        self.navigation_tabs
            .project_path
            .as_ref()
            .and_then(|path| self.workspace_state.file_tree_model_cache.get(path))
    }

    pub(crate) fn refresh_search_panel_file_cache(&mut self) {
        self.workspace_state.refresh_search_panel(
            self.navigation_tabs.project_path.as_deref(),
            Self::normalize_file_search_query(&self.search.search_text),
        );
    }

    pub(crate) fn refresh_search_panel_results_cache(&mut self) {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut projects_hasher = DefaultHasher::new();
        self.workspace_state.recent_projects.hash(&mut projects_hasher);
        let projects_version = projects_hasher.finish();

        let mut sessions_hasher = DefaultHasher::new();
        std::mem::discriminant(&self.general_settings.desktop_locale).hash(&mut sessions_hasher);
        self.session_state.sessions.len().hash(&mut sessions_hasher);
        for session in &self.session_state.sessions {
            session.id.hash(&mut sessions_hasher);
            session.title.hash(&mut sessions_hasher);
            session.directory.hash(&mut sessions_hasher);
            session.time.updated.hash(&mut sessions_hasher);
            self.session_state.session_previews.get(&session.id).hash(&mut sessions_hasher);
            self.input_feedback
                .generated_session_titles
                .get(&session.id)
                .map(|title| title.fallback.as_str())
                .hash(&mut sessions_hasher);
        }
        let sessions_version = sessions_hasher.finish();

        let locale = self.general_settings.desktop_locale;
        let query_projects = &self.workspace_state.recent_projects;
        let sessions = &self.session_state.sessions;
        let previews = &self.session_state.session_previews;
        let generated_titles = &self.input_feedback.generated_session_titles;
        let _ = self.search.refresh_results(
            projects_version,
            query_projects,
            sessions_version,
            sessions,
            previews,
            |session| {
                desktop_i18n::other::session_title(
                    crate::app::i18n::I18n::new(locale),
                    &session.title,
                    previews.get(&session.id).map(String::as_str),
                    generated_titles.get(&session.id),
                )
            },
        );
    }

    pub(crate) fn cached_search_panel_file_results(&self) -> &[String] {
        &self.workspace_state.search_panel_file_cache_results
    }

    pub(crate) fn refresh_file_search_cache(&mut self) {
        let mut state = std::mem::take(&mut self.input_suggestions);
        state.refresh_file_cache(
            self.current_file_index(),
            self.navigation_tabs.project_path.as_deref(),
            self.workspace_state.file_index_revision,
        );
        self.input_suggestions = state;
        crate::app::subagents::refresh_composer_file_cache(self);
    }

    pub(crate) fn cached_file_search_entries(
        &self,
    ) -> &[crate::app::message::chat::input::FileSearchResult] {
        &self.input_suggestions.file_search_cache_entries
    }

    pub(crate) fn set_file_index(&mut self, path: &str, files: Vec<String>) {
        self.workspace_state.set_file_index(path, files);
        self.refresh_search_panel_file_cache();
        self.refresh_file_search_cache();
    }

    pub(crate) fn set_file_tree_snapshot(
        &mut self,
        path: &str,
        snapshot: crate::app::message::project::helpers::FileTreeIndexSnapshot,
    ) {
        self.workspace_state.set_file_tree(path, snapshot.files, snapshot.tree);
        if self.navigation_tabs.project_path.as_deref() == Some(path) {
            self.refresh_search_panel_file_cache();
            self.refresh_file_search_cache();
        }
    }

    pub(crate) fn has_file_index(&self, path: &str) -> bool {
        self.workspace_state.file_index_cache.contains_key(path)
    }

    #[cfg(test)]
    pub(crate) fn can_open_external(&self, target: ExternalOpenApp) -> bool {
        desktop_navigation::external_apps_update::can_open_external(
            &self.external_navigation.open_external_exists,
            target,
        )
    }

    pub fn push_notification(&mut self, message: String) {
        desktop_navigation::components::notification::push_notification(
            &mut self.notification_state.notifications,
            &mut self.notification_state.next_notification_id,
            message,
        );
    }

    pub(crate) fn set_localized_input_error(
        &mut self,
        field: crate::app::i18n::input::ErrorField,
        source: &str,
        arguments: Vec<crate::app::i18n::format::Argument>,
    ) {
        let feedback = crate::app::i18n::input::Feedback::new(source, arguments);
        let target = match field {
            crate::app::i18n::input::ErrorField::General => &mut self.input_feedback.error_message,
            crate::app::i18n::input::ErrorField::WorktreeDelete => {
                &mut self.workspace_state.new_session_delete_error
            }
            crate::app::i18n::input::ErrorField::WorktreeReset => {
                &mut self.workspace_state.new_session_reset_error
            }
        };
        *target = Some(feedback.fallback.clone());
        self.input_feedback.localized_input_errors.insert(field, feedback);
    }
    pub(crate) fn render_input_error(
        &self,
        field: crate::app::i18n::input::ErrorField,
        raw: &str,
    ) -> String {
        self.input_feedback.render_error(
            field,
            crate::app::i18n::I18n::new(self.general_settings.desktop_locale),
            raw,
        )
    }

    pub fn push_localized_notification(
        &mut self,
        source: &str,
        arguments: Vec<crate::app::i18n::format::Argument>,
    ) {
        desktop_navigation::components::notification::push_localized_notification(
            &mut self.notification_state.notifications,
            &mut self.notification_state.next_notification_id,
            source,
            arguments,
        );
    }

    pub fn show_toast(
        &mut self,
        kind: ToastKind,
        message: impl Into<String>,
    ) -> iced::Task<crate::app::Message> {
        let id = desktop_ui_controls::toast::show_toast(
            &mut self.toast_state.active_toast,
            &mut self.toast_state.next_toast_id,
            kind,
            message.into(),
        );
        crate::app::message::after(
            if matches!(kind, ToastKind::Summary { .. }) {
                Duration::from_secs(3)
            } else {
                Duration::from_millis(2200)
            },
            crate::app::Message::Notification(Box::new(NotificationMessage::HideToast(id))),
        )
    }

    pub fn show_localized_toast(
        &mut self,
        kind: ToastKind,
        source: &str,
        arguments: Vec<crate::app::i18n::format::Argument>,
    ) -> iced::Task<crate::app::Message> {
        self.show_message_toast(kind, desktop_i18n::format::Message::new(source, arguments))
    }

    pub fn show_message_toast(
        &mut self,
        kind: ToastKind,
        message: desktop_i18n::format::Message,
    ) -> iced::Task<crate::app::Message> {
        let fallback = message
            .render(desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese))
            .expect("valid toast template");
        let task = self.show_toast(kind, fallback);
        if let Some(toast) = &mut self.toast_state.active_toast {
            toast.localized_message = Some(message);
        }
        task
    }

    pub fn show_success_toast(
        &mut self,
        message: impl Into<String>,
    ) -> iced::Task<crate::app::Message> {
        self.show_toast(ToastKind::Success, message)
    }

    pub fn show_error_toast(
        &mut self,
        message: impl Into<String>,
    ) -> iced::Task<crate::app::Message> {
        self.show_toast(ToastKind::Error, message)
    }

    pub fn show_info_toast(
        &mut self,
        message: impl Into<String>,
    ) -> iced::Task<crate::app::Message> {
        self.show_toast(ToastKind::Info, message)
    }

    pub fn show_warning_toast(
        &mut self,
        message: impl Into<String>,
    ) -> iced::Task<crate::app::Message> {
        self.show_toast(ToastKind::Warning, message)
    }

    pub fn theme(&self) -> Theme {
        self.appearance.app_theme.clone()
    }

    pub fn theme_for_window(&self, window: iced::window::Id) -> Theme {
        desktop_navigation::window_lifecycle::theme_for_surface(
            &self.appearance.app_theme,
            self.task_pet_window_id == Some(window),
        )
    }

    pub fn window_style(&self, theme: &Theme) -> iced::theme::Style {
        desktop_navigation::window_lifecycle::window_style_with_backdrop(
            theme,
            self.appearance.native_backdrop_active,
        )
    }

    pub fn effective_editor_theme(&self) -> Theme {
        self.appearance.effective_editor_theme().clone()
    }

    pub fn effective_editor_theme_ref(&self) -> &Theme {
        self.appearance.effective_editor_theme()
    }
}

#[cfg(test)]
#[path = "app_basic_tests.rs"]
mod app_basic_tests;

#[cfg(test)]
use super::state::ExternalOpenApp;
