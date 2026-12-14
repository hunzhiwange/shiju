use desktop_session::session_gateway::{
    gateway_hook_audit_async, gateway_hook_revoke_async, gateway_hook_trust_async,
    gateway_hooks_async,
};
use crate::app::{App, Message};
use iced::Task;

use super::messages::{HooksMessage, SettingsMessage};
fn catalog_refresh_task() -> Task<Message> {
    Task::perform(async move { gateway_hooks_async(crate::app::config::gateway_client_endpoint()).await }, |result| {
        Message::Settings(SettingsMessage::Hooks(HooksMessage::CatalogLoaded(result)))
    })
}

fn audit_refresh_task() -> Task<Message> {
    Task::perform(async move { gateway_hook_audit_async(crate::app::config::gateway_client_endpoint()).await }, |result| {
        Message::Settings(SettingsMessage::Hooks(HooksMessage::AuditLoaded(result)))
    })
}

fn open_log_directory_task() -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    if !crate::app::config::is_native_loopback_gateway(&endpoint) {
        return Task::none();
    }

    Task::perform(
        async move {
            let client = vw_gateway_client::GatewayClient::new(endpoint.clone())?;
            let directory = gateway_desktop_settings::GatewayDesktopSettingsClient::new(
                client.transport().clone(),
            )
            .hook_log_directory_get()
            .await?;
            desktop_config::config_file_manager::open_gateway_directory_locally(&endpoint, &directory)
                .await
        },
        |result| Message::Settings(SettingsMessage::Hooks(HooksMessage::LogDirectoryOpenFinished(result))),
    )
}

fn trust_task(plugin_id: String, hook_hash: String) -> Task<Message> {
    Task::perform(async move { gateway_hook_trust_async(crate::app::config::gateway_client_endpoint(), &plugin_id, &hook_hash).await }, |result| {
        Message::Settings(SettingsMessage::Hooks(HooksMessage::MutationCompleted(result)))
    })
}

fn revoke_task(plugin_id: String, hook_hash: String) -> Task<Message> {
    Task::perform(
        async move { gateway_hook_revoke_async(crate::app::config::gateway_client_endpoint(), &plugin_id, &hook_hash).await },
        |result| Message::Settings(SettingsMessage::Hooks(HooksMessage::MutationCompleted(result))),
    )
}

#[cfg(test)]
#[path = "hooks_tests.rs"]
mod hooks_tests;

pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
 let SettingsMessage::Hooks(message) = message else { return Task::none(); };
 use desktop_settings_runtime::hooks::{self, Effect};
 match hooks::update(&mut app.hooks_settings, message) {
 Effect::None => Task::none(), Effect::CatalogRefresh => catalog_refresh_task(), Effect::AuditRefresh => audit_refresh_task(),
 Effect::OpenLogDirectory => open_log_directory_task(),
 Effect::OpenWorkingDirectory(path) => {
     let endpoint = crate::app::config::gateway_client_endpoint();
     Task::perform(
         async move {
             desktop_config::config_file_manager::open_gateway_directory_locally(&endpoint, &path)
                 .await
         },
         |result| Message::Settings(SettingsMessage::Hooks(
             HooksMessage::WorkingDirectoryOpenFinished(result),
         )),
     )
 }
 Effect::Trust { plugin_id, hook_hash } => trust_task(plugin_id, hook_hash),
 Effect::Revoke { plugin_id, hook_hash } => revoke_task(plugin_id, hook_hash),
 Effect::Save { enabled, command_logger, plugins_enabled } => crate::app::update_hooks_config_async(move |hooks| {
 hooks.enabled = enabled; hooks.builtin.command_logger = command_logger; hooks.plugins.enabled = plugins_enabled;
 }),
 Effect::Error { source, error } => app.show_localized_toast(crate::app::state::ToastKind::Error, source, vec![error.into()]),
 Effect::MutationSucceeded { source } => Task::batch([
 Task::done(Message::Settings(SettingsMessage::Hooks(HooksMessage::CatalogRefresh))),
 app.show_localized_toast(crate::app::state::ToastKind::Success, source, vec![]),
 ]),
 }
}
