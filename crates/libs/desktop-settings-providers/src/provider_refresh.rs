//! 处理模型提供商设置子模块的目录、认证和连接状态。

use crate::provider_message::Message;
use desktop_config::ConfigAccess;
use gateway_endpoint::GatewayEndpoint;
use desktop_i18n::settings_models::messages::Feedback;

use provider_resolution as model_provider;
use provider_model_cache as provider_models;
use crate::provider_state::ModelCatalogEntry;
use iced::Task;

use crate::provider_message::SettingsMessage;
use crate::provider_message::ProvidersLoaded;
use crate::provider_tasks::load_gateway_providers;
use crate::provider_helpers::{build_catalog_from_sources};

fn providers_refreshed_message(directory: Option<String>, result: ProvidersLoaded) -> Message {
    Message::Settings(SettingsMessage::ProvidersRefreshed(directory, result))
}

fn provider_models_sync_done_message(directory: Option<String>, result: ProvidersLoaded) -> Message {
    Message::Settings(SettingsMessage::ProviderModelsSyncDone(directory, result))
}

fn provider_catalog_loaded_message(
    directory: Option<String>,
    result: Result<Vec<ModelCatalogEntry>, Feedback>,
) -> Message {
    Message::Settings(SettingsMessage::ProviderCatalogLoaded(directory, result))
}

fn popular_providers_saved_message(result: Result<(), Feedback>) -> Message {
    Message::Settings(SettingsMessage::PopularProvidersSaved(result))
}

fn popular_providers_patch(list: Vec<String>) -> serde_json::Value {
    let mut root = serde_json::Map::new();
    root.insert(
        "popular_providers".to_string(),
        serde_json::Value::Array(list.into_iter().map(serde_json::Value::String).collect()),
    );
    serde_json::Value::Object(root)
}

/// 处理 `refresh_task` 对应的用户输入、异步结果或状态转换。
///
/// 参数来自已匹配的消息载荷或当前设置状态，函数只在当前消息边界内产生状态变更。
/// 返回的 `Task` 用于继续执行异步保存、加载或通知清理；没有后续动作时返回空任务。
pub fn refresh_task(
    endpoint: GatewayEndpoint,
    config: ConfigAccess,
    directory: Option<String>,
) -> Task<Message> {
    let request_directory = directory.clone();
    Task::perform(
        async move {
            model_provider::invalidate_cache().await;
            crate::provider_tasks::load_settings(endpoint, config, request_directory.as_deref()).await
        },
        move |result| providers_refreshed_message(directory.clone(), result),
    )
}



/// 处理 `sync_remote_task` 对应的用户输入、异步结果或状态转换。
///
/// 参数来自已匹配的消息载荷或当前设置状态，函数只在当前消息边界内产生状态变更。
/// 返回的 `Task` 用于继续执行异步保存、加载或通知清理；没有后续动作时返回空任务。
pub fn sync_remote_task(
    endpoint: GatewayEndpoint,
    config: ConfigAccess,
    directory: Option<String>,
) -> Task<Message> {
    let request_directory = directory.clone();
    Task::perform(
        async move {
            provider_models::refresh().await;
            model_provider::invalidate_cache().await;
            crate::provider_tasks::load_settings(endpoint, config, request_directory.as_deref()).await
        },
        move |result| provider_models_sync_done_message(directory.clone(), result),
    )
}

/// 处理 `load_catalog_task` 对应的用户输入、异步结果或状态转换。
///
/// 参数来自已匹配的消息载荷或当前设置状态，函数只在当前消息边界内产生状态变更。
/// 返回的 `Task` 用于继续执行异步保存、加载或通知清理；没有后续动作时返回空任务。
pub fn load_catalog_task(endpoint: GatewayEndpoint, directory: Option<String>) -> Task<Message> {
    let request_directory = directory.clone();
    Task::perform(
        async move {
            model_provider::invalidate_cache().await;
            let providers = load_gateway_providers(endpoint, request_directory.as_deref())
                .await
                .map_err(Feedback::gateway)?;
            let raw_providers = provider_models::get().await;
            Ok(build_catalog_from_sources(&raw_providers, &providers))
        },
        move |result| provider_catalog_loaded_message(directory.clone(), result),
    )
}

/// 处理 `save_popular_providers_task` 对应的用户输入、异步结果或状态转换。
///
/// 参数来自已匹配的消息载荷或当前设置状态，函数只在当前消息边界内产生状态变更。
/// 返回的 `Task` 用于继续执行异步保存、加载或通知清理；没有后续动作时返回空任务。
pub fn save_popular_providers_task(config: ConfigAccess, list: Vec<String>) -> Task<Message> {
    Task::perform(
        async move {
            config.patch_full_agent_config_async(popular_providers_patch(list))
                .await
                .map_err(Feedback::gateway)
        },
        popular_providers_saved_message,
    )
}

#[cfg(test)]
#[path = "provider_refresh_tests.rs"]
mod tests;
