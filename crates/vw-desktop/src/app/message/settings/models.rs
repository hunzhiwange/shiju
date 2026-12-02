//! 处理系统设置页面中对应功能区的消息、校验和配置持久化。

use crate::app::components::input_panel::MODEL_POPOVER_SCROLL_ID;
use crate::app::config;
use crate::app::{App, Message};
use iced::Task;

use super::messages::SettingsMessage;

fn persist_status_effect(
    app: &mut App,
    effect: desktop_settings_providers::models::ModelEffect,
) -> Task<Message> {
    let Some((select_automatic, save)) =
        desktop_settings_providers::model_update::persist_status_effect(
            &mut app.model_settings,
            effect,
            config::gateway_client_endpoint(),
            app.session_state.auto_model,
            &app.session_state.model,
        )
    else {
        return Task::none();
    };
    let preferences =
        if select_automatic { app.save_automatic_model_preference() } else { Task::none() };
    let directory = app.model_settings.catalog_directory.clone();
    Task::batch([preferences, save.map(move |message| map_model_result(message, directory.clone()))])
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod models_tests;

/// 模型目录使用当前会话的目录，草稿尚未分配目录时使用项目目录。
pub(crate) fn model_catalog_directory(app: &App) -> Option<String> {
    let project = app.navigation_tabs.project_path.as_deref();
    let known = app
        .session_state
        .active_session_id
        .as_deref()
        .and_then(|id| app.known_session_directory(id))
        .or_else(|| {
            app.current_session_runtime_ref()
                .and_then(|runtime| runtime.draft.as_ref())
                .filter(|draft| project == Some(draft.project_path.as_str()))
                .map(|draft| draft.directory.clone())
        });
    desktop_session::message::chat::stream::projection::directory_for_save(known, project)
}

pub(crate) fn models_refresh_task(app: &mut App) -> Task<Message> {
    load_models_task(app, false)
}

fn load_models_task(app: &mut App, refresh: bool) -> Task<Message> {
    let directory = model_catalog_directory(app);
    if app.model_settings.catalog_directory != directory {
        app.model_settings.providers.clear();
        app.model_settings.catalog_directory.clone_from(&directory);
    }
    app.model_settings.loading = true;
    let endpoint = config::gateway_client_endpoint();
    let request_directory = directory.clone();
    Task::perform(
        async move {
            desktop_settings_providers::model_tasks::load_models_for_directory(
                endpoint,
                request_directory.as_deref(),
                refresh,
            )
            .await
        },
        move |res| Message::Settings(SettingsMessage::ModelsRefreshed(directory.clone(), res)),
    )
}

/// 处理 `update` 对应的用户输入、异步结果或状态转换。
///
/// 参数来自已匹配的消息载荷或当前设置状态，函数只在当前消息边界内产生状态变更。
/// 返回的 `Task` 用于继续执行异步保存、加载或通知清理；没有后续动作时返回空任务。
pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
    use desktop_settings_providers::models as domain;
    let message = match message {
        SettingsMessage::ModelsRefresh => domain::ModelMessage::ModelsRefresh,
        SettingsMessage::ModelsRefreshed(directory, result) => {
            if directory != model_catalog_directory(app) {
                if app.model_settings.catalog_directory == directory && app.model_settings.loading {
                    return models_refresh_task(app);
                }
                return Task::none();
            }
            domain::ModelMessage::ModelsRefreshed(result)
        }
        SettingsMessage::ModelQueryChanged(v0) => domain::ModelMessage::ModelQueryChanged(v0),
        SettingsMessage::ModelCapabilityFilterSelected(filter) => {
            domain::ModelMessage::ModelCapabilityFilterSelected(filter)
        }
        SettingsMessage::ModelToggle(v0, v1, v2) => domain::ModelMessage::ModelToggle(v0, v1, v2),
        SettingsMessage::ModelsSetAll(v0) => domain::ModelMessage::ModelsSetAll(v0),
        SettingsMessage::ProviderModelsSetAll(v0, v1) => {
            domain::ModelMessage::ProviderModelsSetAll(v0, v1)
        }
        SettingsMessage::ProviderModelsReset(v0) => domain::ModelMessage::ProviderModelsReset(v0),
        SettingsMessage::ProviderModelsResetCompleted(directory, changes, result) => {
            if directory != model_catalog_directory(app) {
                app.model_settings.saving = false;
                return models_refresh_task(app);
            }
            domain::ModelMessage::ProviderModelsResetCompleted(changes, result)
        }
        SettingsMessage::ProviderModelsExpansionToggled(v0) => {
            domain::ModelMessage::ProviderModelsExpansionToggled(v0)
        }
        SettingsMessage::ModelStatusesSaved(v0, v1) => {
            domain::ModelMessage::ModelStatusesSaved(v0, v1)
        }
        SettingsMessage::ModelDetailOpen(v0, v1) => domain::ModelMessage::ModelDetailOpen(v0, v1),
        SettingsMessage::ModelDetailClose => domain::ModelMessage::ModelDetailClose,
        SettingsMessage::ModelDetailToggleRaw => domain::ModelMessage::ModelDetailToggleRaw,
        _ => return Task::none(),
    };
    match domain::update(&mut app.model_settings, message) {
        domain::ModelEffect::None => Task::none(),
        domain::ModelEffect::Refresh => load_models_task(app, true),
        effect @ domain::ModelEffect::Save(_) => persist_status_effect(app, effect),
        effect @ domain::ModelEffect::Reset(_, _) => persist_status_effect(app, effect),
        domain::ModelEffect::QueryChanged if app.popover_visibility.model => {
            iced::widget::operation::scroll_to(
                iced::widget::Id::new(MODEL_POPOVER_SCROLL_ID),
                iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
            )
        }
        domain::ModelEffect::QueryChanged => Task::none(),
    }
}

fn map_model_result(
    message: desktop_settings_providers::models::ModelMessage,
    directory: Option<String>,
) -> Message {
    use desktop_settings_providers::models::ModelMessage as Local;
    Message::Settings(match message {
        Local::ModelStatusesSaved(changes, result) => {
            SettingsMessage::ModelStatusesSaved(changes, result)
        }
        Local::ProviderModelsResetCompleted(changes, result) => {
            SettingsMessage::ProviderModelsResetCompleted(directory, changes, result)
        }
        _ => unreachable!("model persistence only returns save completion messages"),
    })
}
