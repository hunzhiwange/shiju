//! Inject the gateway and configuration access into provider refresh work.
use crate::app::{App, Message, config};
use super::super::messages::SettingsMessage;
use desktop_settings_providers::provider_message::{Message as Effect, SettingsMessage as Local};
use iced::Task;

pub fn refresh_for_current_project(app: &mut App) -> Task<Message> {
    let directory = super::super::model_catalog_directory(app);
    let close = desktop_settings_providers::provider_update::change_directory(
        &mut app.provider_settings,
        config::gateway_client_endpoint(),
        directory.clone(),
    )
    .map(super::updates::map);
    app.provider_settings.loading = true;
    app.provider_settings.connect_error = None;
    app.provider_settings.save_error = None;
    Task::batch([close, refresh_task(directory)])
}

pub fn refresh_task(directory: Option<String>) -> iced::Task<Message> {
    desktop_settings_providers::provider_refresh::refresh_task(
        config::gateway_client_endpoint(), super::models::access(), directory,
    ).map(|event| match event {
        Effect::Settings(Local::ProvidersRefreshed(directory, result)) => {
            Message::Settings(SettingsMessage::ProvidersRefreshed(directory, result))
        }
        _ => unreachable!("provider refresh result"),
    })
}
