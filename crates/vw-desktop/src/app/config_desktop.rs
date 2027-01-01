use super::gateway::{
    gateway_client_endpoint,
};
use crate::app::{App, Message};
use desktop_task_board::detail::reply::ReplyModelPreference;
use gateway_desktop_settings::{
    TASK_DETAIL_COMMENT_ONLY_PREF_KEY, TASK_DETAIL_REPLY_AGENT_PREF_KEY,
    TASK_DETAIL_REPLY_MODEL_PREF_KEY,
};
use iced::Task;
use serde_json::{Map, Value};
pub use desktop_config::config_desktop::{PatchTarget, DesktopPreferencesPersistence, PreferencesScope, preferences_scope, ChatModelPreferences, ProjectPreferencesScope};
#[path = "config_project_chat.rs"]
mod project_chat;
pub(super) fn preferences_message(message: desktop_config::config_desktop::PreferencesMessage) -> Message {
    use desktop_config::config_desktop::PreferencesMessage as Local;
    match message {
        Local::ProjectChatPreferencesLoaded(scope, revision, result) => {
            Message::ProjectChatPreferencesLoaded(Box::new((scope, revision, result)))
        }
        Local::DesktopPreferencesSaved(scope, result) => {
            Message::DesktopPreferencesSaved(Box::new(scope), result)
        }
        Local::TaskPetSizeSaved(scope, result) => Message::View(Box::new(
            crate::app::message::ViewMessage::TaskPetSizeSaved(scope, result),
        )),
        Local::SystemSettingsSaved(scope, section, result) => {
            Message::SystemSettingsSaved(Box::new(scope), section, result)
        }
        Local::ProjectChatPreferencesSaved(scope, result) => {
            Message::ProjectChatPreferencesSaved(Box::new(scope), result)
        }
    }
}
impl App {
    pub(crate) fn set_task_pet_scale(&mut self, scale: f32) -> Result<(), &'static str> {
        desktop_task_board::pet_state::set_task_pet_scale(&mut self.pet_state.task_pet_scale, scale)
    }

    pub(crate) fn apply_task_pet_preferences(&mut self, cfg: &Value) {
        desktop_task_board::pet_state::apply_task_pet_preferences(
            cfg,
            &mut self.pet_state.task_pet_avatar_kind,
            &mut self.pet_state.task_pet_scale,
            &mut self.companion_navigation.task_pet_visible,
        );
    }

    pub(crate) fn save_task_pet_size(&mut self, scale: f32) -> Task<Message> {
        let endpoint = gateway_client_endpoint();
        self.task_pet_size_pending = Some(preferences_scope(&endpoint));
        self.desktop_preferences_persistence.enqueue_companion_size(endpoint,
            serde_json::json!({ "avatar": self.pet_state.task_pet_avatar_kind, "scale": scale, "visible": self.companion_navigation.task_pet_visible }))
            .map(super::desktop::preferences_message)
    }

    pub(crate) fn save_task_pet_preferences(&mut self) -> Task<Message> {
        self.save_desktop_preference(
            "mini_companion",
            serde_json::json!({
                "avatar": self.pet_state.task_pet_avatar_kind,
                "scale": if self.task_pet_size_pending.is_some() { self.task_pet_preview_scale() } else { self.pet_state.task_pet_scale },
                "visible": self.companion_navigation.task_pet_visible,
            }),
        )
    }

    pub(crate) fn save_desktop_preference(&mut self, key: &str, value: Value) -> Task<Message> {
        self.save_desktop_preferences(Map::from_iter([(key.to_owned(), value)]))
    }

    pub(crate) fn remember_task_comment_delivery(&mut self, comment_only: bool) -> Task<Message> {
        let scope = preferences_scope(&gateway_client_endpoint());
        self.task_board.detail_reply_preferences.entry(scope).or_default().comment_only =
            comment_only;
        self.save_desktop_preference(TASK_DETAIL_COMMENT_ONLY_PREF_KEY, comment_only.into())
    }

    pub(crate) fn remember_task_comment_agent(&mut self, agent: Option<String>) -> Task<Message> {
        let scope = preferences_scope(&gateway_client_endpoint());
        let value = serde_json::json!(agent);
        self.task_board.detail_reply_preferences.entry(scope).or_default().agent = agent;
        self.save_desktop_preference(TASK_DETAIL_REPLY_AGENT_PREF_KEY, value)
    }

    pub(crate) fn remember_task_comment_model(
        &mut self,
        model: Option<ReplyModelPreference>,
    ) -> Task<Message> {
        let scope = preferences_scope(&gateway_client_endpoint());
        let value = serde_json::json!(model);
        self.task_board.detail_reply_preferences.entry(scope).or_default().model = model;
        self.save_desktop_preference(TASK_DETAIL_REPLY_MODEL_PREF_KEY, value)
    }

    pub(crate) fn restore_task_comment_preferences(&mut self, cfg: &Value) {
        let scope = preferences_scope(&gateway_client_endpoint());
        let persistence = &self.desktop_preferences_persistence;
        let can_restore = |key| !persistence.desktop_preference_edited(&scope, key);
        let preferences =
            self.task_board.detail_reply_preferences.entry(scope.clone()).or_default();
        if can_restore(TASK_DETAIL_COMMENT_ONLY_PREF_KEY) {
            preferences.comment_only = cfg
                .get(TASK_DETAIL_COMMENT_ONLY_PREF_KEY)
                .and_then(Value::as_bool)
                .unwrap_or_default();
        }
        if can_restore(TASK_DETAIL_REPLY_AGENT_PREF_KEY) {
            preferences.agent = cfg
                .get(TASK_DETAIL_REPLY_AGENT_PREF_KEY)
                .and_then(Value::as_str)
                .filter(|agent| {
                    agent
                        .strip_prefix(vw_api_agent_scheduler::TASK_REPLY_PROFILE_PREFIX)
                        .is_some_and(|id| !id.is_empty())
                })
                .map(str::to_owned);
        }
        if can_restore(TASK_DETAIL_REPLY_MODEL_PREF_KEY) {
            preferences.model = cfg
                .get(TASK_DETAIL_REPLY_MODEL_PREF_KEY)
                .and_then(|model| serde_json::from_value(model.clone()).ok());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn restore_workbench_preferences(&mut self, cfg: &Value) {
        let scope = preferences_scope(&gateway_client_endpoint());
        if !self.desktop_preference_edited(
            &scope,
            crate::app::cli_workbench::WORKBENCH_SIDEBAR_COLLAPSED,
        ) {
            self.cli_workbench.restore_sidebar_preference(cfg);
        }
        if !self.desktop_preference_edited(
            &scope,
            gateway_desktop_settings::WORKBENCH_AGENT_LAUNCH_PREF_KEY,
        ) {
            let preferences = crate::app::cli_workbench::LaunchPreferences::from_config(cfg);
            self.cli_workbench.set_launch_preferences(scope.clone(), preferences.clone());
            self.terminal_ssh.set_launch_preferences(scope, preferences);
        }
    }

    pub(crate) fn save_desktop_preferences(&mut self, fields: Map<String, Value>) -> Task<Message> {
        if fields.is_empty() {
            return Task::none();
        }
        self.desktop_preferences_persistence.enqueue(gateway_client_endpoint(), fields).map(super::desktop::preferences_message)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn desktop_preference_edited(&self, scope: &PreferencesScope, key: &str) -> bool {
        self.desktop_preferences_persistence.desktop_preference_edited(scope, key)
    }

    pub(crate) fn retain_unedited_desktop_preferences(&self, cfg: &mut Value) {
        self.desktop_preferences_persistence.retain_unedited_desktop_preferences(
            &preferences_scope(&gateway_client_endpoint()), cfg);
    }

    pub(crate) fn desktop_preferences_saved(
        &mut self,
        scope: PreferencesScope,
        result: Result<(), String>,
    ) -> Task<Message> {
        let next = self.desktop_preferences_persistence.finished(scope, PatchTarget::Desktop).map(super::desktop::preferences_message);
        match result {
            Ok(()) => next,
            Err(error) => {
                Task::batch([next, self.show_localized_toast(crate::app::state::ToastKind::Error, "桌面偏好未保存：%s", vec![error.into()])])
            }
        }
    }
}


pub(crate) fn load_scoped_desktop_preferences(
    endpoint: gateway_endpoint::GatewayEndpoint,
) -> Task<Message> {
    let scope = preferences_scope(&endpoint);
    Task::perform(
        async move { desktop_config::ConfigAccess::new(endpoint, None).load_app_config_async().await },
        move |result| Message::ScopedBootstrapAppConfig(Box::new((scope.clone(), result))),
    )
}

pub async fn load_app_config_async() -> Result<serde_json::Value, String> {
    config_access().load_app_config_async().await
}

pub async fn save_app_config_async(v: serde_json::Value) -> Result<(), String> {
    config_access().save_app_config_async(v).await
}

pub async fn update_agents_compat_registry_result_async(
    update: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>),
) -> Result<(), String> {
    config_access().update_agents_compat_registry_result_async(update).await
}

#[cfg(target_arch = "wasm32")]
pub fn update_agents_compat_registry_async(
    update: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>) + 'static,
) -> Task<Message> {
    config_access().update_agents_compat_registry_async(update).map(|saved|
        Message::Settings(Box::new(crate::app::message::SettingsMessage::AgentConfigSaved { tag: saved.tag, result: saved.result })))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn update_agents_compat_registry_async(
    update: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>) + Send + 'static,
) -> Task<Message> {
    config_access().update_agents_compat_registry_async(update).map(|saved|
        Message::Settings(Box::new(crate::app::message::SettingsMessage::AgentConfigSaved { tag: saved.tag, result: saved.result })))
}

pub fn load_app_config() -> serde_json::Value {
    config_access().load_app_config()
}

pub fn save_app_config(v: &serde_json::Value) {
    config_access().save_app_config(v)
}

pub fn set_config_field(key: &str, value: serde_json::Value) {
    config_access().set_config_field(key, value)
}

#[cfg(target_arch = "wasm32")]
pub fn load_project_chat_preferences(
    _project_path: &str,
) -> Option<(String, Option<String>)> {
    config_access().load_project_chat_preferences(_project_path)
}

#[cfg(target_arch = "wasm32")]
pub fn save_project_chat_preferences(
    _project_path: &str,
    _model: &str,
    _acp_agent: Option<&str>,
) {
    config_access().save_project_chat_preferences(_project_path, _model, _acp_agent)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_project_chat_preferences(project_path: &str) -> Option<(String, Option<String>)> {
    config_access().load_project_chat_preferences(project_path)
}

pub async fn load_project_chat_preferences_async(
    project_path: &str,
) -> Result<Option<(String, Option<String>)>, String> {
    config_access().load_project_chat_preferences_async(project_path).await
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_project_chat_preferences(
    project_path: &str,
    model: &str,
    acp_agent: Option<&str>,
) {
    config_access().save_project_chat_preferences(project_path, model, acp_agent)
}

pub async fn save_project_chat_preferences_async(
    project_path: &str,
    model: &str,
    acp_agent: Option<&str>,
) -> Result<(), String> {
    config_access().save_project_chat_preferences_async(project_path, model, acp_agent).await
}

#[cfg(target_arch = "wasm32")]
pub fn load_json_tool_content() -> String {
    config_access().load_json_tool_content()
}

#[cfg(target_arch = "wasm32")]
pub fn save_json_tool_content(_content: &str) {
    config_access().save_json_tool_content(_content)
}

#[cfg(target_arch = "wasm32")]
pub fn load_sql_tool_content() -> String {
    config_access().load_sql_tool_content()
}

#[cfg(target_arch = "wasm32")]
pub fn save_sql_tool_content(_content: &str) {
    config_access().save_sql_tool_content(_content)
}

#[cfg(target_arch = "wasm32")]
pub fn load_html_tool_content() -> String {
    config_access().load_html_tool_content()
}

#[cfg(target_arch = "wasm32")]
pub fn save_html_tool_content(_content: &str) {
    config_access().save_html_tool_content(_content)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_json_tool_content() -> String {
    config_access().load_json_tool_content()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_json_tool_content(content: &str) {
    config_access().save_json_tool_content(content)
}

pub async fn save_json_tool_content_async(content: &str) -> Result<(), String> {
    config_access().save_json_tool_content_async(content).await
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_sql_tool_content() -> String {
    config_access().load_sql_tool_content()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_sql_tool_content(content: &str) {
    config_access().save_sql_tool_content(content)
}

pub async fn save_sql_tool_content_async(content: &str) -> Result<(), String> {
    config_access().save_sql_tool_content_async(content).await
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_html_tool_content() -> String {
    config_access().load_html_tool_content()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_html_tool_content(content: &str) {
    config_access().save_html_tool_content(content)
}

pub async fn save_html_tool_content_async(content: &str) -> Result<(), String> {
    config_access().save_html_tool_content_async(content).await
}

#[cfg(test)]
#[path = "config_desktop_tests.rs"]
pub(in crate::app) mod config_desktop_tests;

fn config_access() -> desktop_config::ConfigAccess {
    desktop_config::ConfigAccess::new(gateway_client_endpoint(), None)
}

#[cfg(test)]
pub(crate) use desktop_config::config_desktop::session_reasoning_efforts_from_config;
