use super::super::messages::SettingsMessage;
use crate::app::{App, Message};
use desktop_settings_providers::provider_message::{Message as Effect, SettingsMessage as Local};
use iced::Task;
pub(super) fn map(effect: Effect) -> Message {
    match effect {
        Effect::Settings(message) => Message::Settings(Box::new(match message {
            Local::ProvidersRefresh => SettingsMessage::ProvidersRefresh,
            Local::ProviderModelsSyncRemote => SettingsMessage::ProviderModelsSyncRemote,
            Local::ProviderModelsSyncTick => SettingsMessage::ProviderModelsSyncTick,
            Local::ProviderModelsSyncDone(directory, result) => {
                SettingsMessage::ProviderModelsSyncDone(directory, result)
            }
            Local::ProvidersRefreshed(directory, result) => {
                SettingsMessage::ProvidersRefreshed(directory, result)
            }
            Local::ProviderConnection(event) => SettingsMessage::ProviderConnection(event),
            Local::ProviderConnectOpen(v0) => SettingsMessage::ProviderConnectOpen(v0),
            Local::ProviderConnectClose => SettingsMessage::ProviderConnectClose,
            Local::ProviderConnectApiKeyChanged(v0) => {
                SettingsMessage::ProviderConnectApiKeyChanged(v0)
            }
            Local::ProviderConnectSubmit => SettingsMessage::ProviderConnectSubmit,
            Local::ProviderConnectDone(directory, result) => {
                SettingsMessage::ProviderConnectDone(directory, result)
            }
            Local::ProviderDisconnectRequested(v0) => {
                SettingsMessage::ProviderDisconnectRequested(v0)
            }
            Local::ProviderDisconnectCanceled => SettingsMessage::ProviderDisconnectCanceled,
            Local::ProviderDisconnectConfirmed(v0) => {
                SettingsMessage::ProviderDisconnectConfirmed(v0)
            }
            Local::ProviderDisconnectDone(directory, result) => {
                SettingsMessage::ProviderDisconnectDone(directory, result)
            }
            Local::ProviderDisconnect(v0) => SettingsMessage::ProviderDisconnect(v0),
            Local::CustomProviderOpen => SettingsMessage::CustomProviderOpen,
            Local::CustomProviderEditOpen(v0) => SettingsMessage::CustomProviderEditOpen(v0),
            Local::CustomProviderEditLoaded(directory, result) => {
                SettingsMessage::CustomProviderEditLoaded(directory, result)
            }
            Local::CustomProviderClose => SettingsMessage::CustomProviderClose,
            Local::CustomProviderTabSelected(v0) => SettingsMessage::CustomProviderTabSelected(v0),
            Local::CustomProviderIdChanged(v0) => SettingsMessage::CustomProviderIdChanged(v0),
            Local::CustomProviderNameChanged(v0) => SettingsMessage::CustomProviderNameChanged(v0),
            Local::CustomProviderBaseUrlChanged(v0) => {
                SettingsMessage::CustomProviderBaseUrlChanged(v0)
            }
            Local::CustomProviderProtocolToggled(protocol, enabled) => {
                SettingsMessage::CustomProviderProtocolToggled(protocol, enabled)
            }
            Local::CustomProviderApiKeyChanged(v0) => {
                SettingsMessage::CustomProviderApiKeyChanged(v0)
            }
            Local::CustomProviderHeaderAdd => SettingsMessage::CustomProviderHeaderAdd,
            Local::CustomProviderHeaderRemove(v0) => {
                SettingsMessage::CustomProviderHeaderRemove(v0)
            }
            Local::CustomProviderHeaderKeyChanged(v0, v1) => {
                SettingsMessage::CustomProviderHeaderKeyChanged(v0, v1)
            }
            Local::CustomProviderHeaderValueChanged(v0, v1) => {
                SettingsMessage::CustomProviderHeaderValueChanged(v0, v1)
            }
            Local::CustomProviderModelOpen(v0) => SettingsMessage::CustomProviderModelOpen(v0),
            Local::CustomProviderModelClose => SettingsMessage::CustomProviderModelClose,
            Local::CustomProviderModelTabSelected(v0) => {
                SettingsMessage::CustomProviderModelTabSelected(v0)
            }
            Local::CustomProviderModelModalIdChanged(v0) => {
                SettingsMessage::CustomProviderModelModalIdChanged(v0)
            }
            Local::CustomProviderModelModalNameChanged(v0) => {
                SettingsMessage::CustomProviderModelModalNameChanged(v0)
            }
            Local::CustomProviderModelModalFamilyChanged(v0) => {
                SettingsMessage::CustomProviderModelModalFamilyChanged(v0)
            }
            Local::CustomProviderModelContextTargetChanged(v0) => {
                SettingsMessage::CustomProviderModelContextTargetChanged(v0)
            }
            Local::CustomProviderModelsContextTargetChanged(v0) => {
                SettingsMessage::CustomProviderModelsContextTargetChanged(v0)
            }
            Local::CustomProviderModelModalContextLimitChanged(v0) => {
                SettingsMessage::CustomProviderModelModalContextLimitChanged(v0)
            }
            Local::CustomProviderModelModalInputLimitChanged(v0) => {
                SettingsMessage::CustomProviderModelModalInputLimitChanged(v0)
            }
            Local::CustomProviderModelModalOutputLimitChanged(v0) => {
                SettingsMessage::CustomProviderModelModalOutputLimitChanged(v0)
            }
            Local::CustomProviderModelModalReasoningChanged(v0) => {
                SettingsMessage::CustomProviderModelModalReasoningChanged(v0)
            }
            Local::CustomProviderModelModalReasoningEffortToggled(v0, v1) => {
                SettingsMessage::CustomProviderModelModalReasoningEffortToggled(v0, v1)
            }
            Local::CustomProviderModelModalToolCallChanged(v0) => {
                SettingsMessage::CustomProviderModelModalToolCallChanged(v0)
            }
            Local::CustomProviderModelModalTemperatureChanged(v0) => {
                SettingsMessage::CustomProviderModelModalTemperatureChanged(v0)
            }
            Local::CustomProviderModelModalAttachmentChanged(v0) => {
                SettingsMessage::CustomProviderModelModalAttachmentChanged(v0)
            }
            Local::CustomProviderModelModalInterleavedChanged(v0) => {
                SettingsMessage::CustomProviderModelModalInterleavedChanged(v0)
            }
            Local::CustomProviderModelModalInputModalityToggled(v0, v1) => {
                SettingsMessage::CustomProviderModelModalInputModalityToggled(v0, v1)
            }
            Local::CustomProviderModelModalOutputModalityToggled(v0, v1) => {
                SettingsMessage::CustomProviderModelModalOutputModalityToggled(v0, v1)
            }
            Local::CustomProviderModelShrinkContext => {
                SettingsMessage::CustomProviderModelShrinkContext
            }
            Local::CustomProviderModelResetLimits => {
                SettingsMessage::CustomProviderModelResetLimits
            }
            Local::CustomProviderModelsShrinkContext => {
                SettingsMessage::CustomProviderModelsShrinkContext
            }
            Local::CustomProviderModelModalSave => SettingsMessage::CustomProviderModelModalSave,
            Local::CustomProviderModelRemove(v0) => SettingsMessage::CustomProviderModelRemove(v0),
            Local::CustomProviderModelEnabledToggled(v0, v1) => {
                SettingsMessage::CustomProviderModelEnabledToggled(v0, v1)
            }
            Local::CustomProviderModelFilterSelected(v0) => {
                SettingsMessage::CustomProviderModelFilterSelected(v0)
            }
            Local::CustomProviderModelsDiscover => SettingsMessage::CustomProviderModelsDiscover,
            Local::CustomProviderModelsDiscovered { provider_id, result } => {
                SettingsMessage::CustomProviderModelsDiscovered { provider_id, result }
            }
            Local::CustomProviderSave => SettingsMessage::CustomProviderSave,
            Local::CustomProviderSaveDone(directory, result) => {
                SettingsMessage::CustomProviderSaveDone(directory, result)
            }
            Local::PopularProviderRemove(v0) => SettingsMessage::PopularProviderRemove(v0),
            Local::PopularProvidersSaved(v0) => SettingsMessage::PopularProvidersSaved(v0),
            Local::ProviderCatalogOpen => SettingsMessage::ProviderCatalogOpen,
            Local::ProviderCatalogClose => SettingsMessage::ProviderCatalogClose,
            Local::ProviderCatalogQueryChanged(v0) => {
                SettingsMessage::ProviderCatalogQueryChanged(v0)
            }
            Local::ProviderCatalogLoaded(directory, result) => {
                SettingsMessage::ProviderCatalogLoaded(directory, result)
            }
            Local::ProviderCatalogAddToPopular(v0) => {
                SettingsMessage::ProviderCatalogAddToPopular(v0)
            }
        })),
        Effect::Warning(_) | Effect::SyncAccount | Effect::OpenBrowser(_) => {
            unreachable!("synchronous provider effect")
        }
    }
}
pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
    let message = match message {
        SettingsMessage::ProvidersRefresh => Local::ProvidersRefresh,
        SettingsMessage::ProviderModelsSyncRemote => Local::ProviderModelsSyncRemote,
        SettingsMessage::ProviderModelsSyncTick => Local::ProviderModelsSyncTick,
        SettingsMessage::ProviderModelsSyncDone(directory, result) => {
            Local::ProviderModelsSyncDone(directory, result)
        }
        SettingsMessage::ProvidersRefreshed(directory, result) => {
            Local::ProvidersRefreshed(directory, result)
        }
        SettingsMessage::ProviderConnection(event) => Local::ProviderConnection(event),
        SettingsMessage::ProviderConnectOpen(v0) => Local::ProviderConnectOpen(v0),
        SettingsMessage::ProviderConnectClose => Local::ProviderConnectClose,
        SettingsMessage::ProviderConnectApiKeyChanged(v0) => {
            Local::ProviderConnectApiKeyChanged(v0)
        }
        SettingsMessage::ProviderConnectSubmit => Local::ProviderConnectSubmit,
        SettingsMessage::ProviderConnectDone(directory, result) => {
            Local::ProviderConnectDone(directory, result)
        }
        SettingsMessage::ProviderDisconnectRequested(v0) => Local::ProviderDisconnectRequested(v0),
        SettingsMessage::ProviderDisconnectCanceled => Local::ProviderDisconnectCanceled,
        SettingsMessage::ProviderDisconnectConfirmed(v0) => Local::ProviderDisconnectConfirmed(v0),
        SettingsMessage::ProviderDisconnectDone(directory, result) => {
            Local::ProviderDisconnectDone(directory, result)
        }
        SettingsMessage::ProviderDisconnect(v0) => Local::ProviderDisconnect(v0),
        SettingsMessage::CustomProviderOpen => Local::CustomProviderOpen,
        SettingsMessage::CustomProviderEditOpen(v0) => Local::CustomProviderEditOpen(v0),
        SettingsMessage::CustomProviderEditLoaded(directory, result) => {
            Local::CustomProviderEditLoaded(directory, result)
        }
        SettingsMessage::CustomProviderClose => Local::CustomProviderClose,
        SettingsMessage::CustomProviderTabSelected(v0) => Local::CustomProviderTabSelected(v0),
        SettingsMessage::CustomProviderIdChanged(v0) => Local::CustomProviderIdChanged(v0),
        SettingsMessage::CustomProviderNameChanged(v0) => Local::CustomProviderNameChanged(v0),
        SettingsMessage::CustomProviderBaseUrlChanged(v0) => {
            Local::CustomProviderBaseUrlChanged(v0)
        }
        SettingsMessage::CustomProviderProtocolToggled(protocol, enabled) => {
            Local::CustomProviderProtocolToggled(protocol, enabled)
        }
        SettingsMessage::CustomProviderApiKeyChanged(v0) => Local::CustomProviderApiKeyChanged(v0),
        SettingsMessage::CustomProviderHeaderAdd => Local::CustomProviderHeaderAdd,
        SettingsMessage::CustomProviderHeaderRemove(v0) => Local::CustomProviderHeaderRemove(v0),
        SettingsMessage::CustomProviderHeaderKeyChanged(v0, v1) => {
            Local::CustomProviderHeaderKeyChanged(v0, v1)
        }
        SettingsMessage::CustomProviderHeaderValueChanged(v0, v1) => {
            Local::CustomProviderHeaderValueChanged(v0, v1)
        }
        SettingsMessage::CustomProviderModelOpen(v0) => Local::CustomProviderModelOpen(v0),
        SettingsMessage::CustomProviderModelClose => Local::CustomProviderModelClose,
        SettingsMessage::CustomProviderModelTabSelected(v0) => {
            Local::CustomProviderModelTabSelected(v0)
        }
        SettingsMessage::CustomProviderModelModalIdChanged(v0) => {
            Local::CustomProviderModelModalIdChanged(v0)
        }
        SettingsMessage::CustomProviderModelModalNameChanged(v0) => {
            Local::CustomProviderModelModalNameChanged(v0)
        }
        SettingsMessage::CustomProviderModelModalFamilyChanged(v0) => {
            Local::CustomProviderModelModalFamilyChanged(v0)
        }
        SettingsMessage::CustomProviderModelContextTargetChanged(v0) => {
            Local::CustomProviderModelContextTargetChanged(v0)
        }
        SettingsMessage::CustomProviderModelsContextTargetChanged(v0) => {
            Local::CustomProviderModelsContextTargetChanged(v0)
        }
        SettingsMessage::CustomProviderModelModalContextLimitChanged(v0) => {
            Local::CustomProviderModelModalContextLimitChanged(v0)
        }
        SettingsMessage::CustomProviderModelModalInputLimitChanged(v0) => {
            Local::CustomProviderModelModalInputLimitChanged(v0)
        }
        SettingsMessage::CustomProviderModelModalOutputLimitChanged(v0) => {
            Local::CustomProviderModelModalOutputLimitChanged(v0)
        }
        SettingsMessage::CustomProviderModelModalReasoningChanged(v0) => {
            Local::CustomProviderModelModalReasoningChanged(v0)
        }
        SettingsMessage::CustomProviderModelModalReasoningEffortToggled(v0, v1) => {
            Local::CustomProviderModelModalReasoningEffortToggled(v0, v1)
        }
        SettingsMessage::CustomProviderModelModalToolCallChanged(v0) => {
            Local::CustomProviderModelModalToolCallChanged(v0)
        }
        SettingsMessage::CustomProviderModelModalTemperatureChanged(v0) => {
            Local::CustomProviderModelModalTemperatureChanged(v0)
        }
        SettingsMessage::CustomProviderModelModalAttachmentChanged(v0) => {
            Local::CustomProviderModelModalAttachmentChanged(v0)
        }
        SettingsMessage::CustomProviderModelModalInterleavedChanged(v0) => {
            Local::CustomProviderModelModalInterleavedChanged(v0)
        }
        SettingsMessage::CustomProviderModelModalInputModalityToggled(v0, v1) => {
            Local::CustomProviderModelModalInputModalityToggled(v0, v1)
        }
        SettingsMessage::CustomProviderModelModalOutputModalityToggled(v0, v1) => {
            Local::CustomProviderModelModalOutputModalityToggled(v0, v1)
        }
        SettingsMessage::CustomProviderModelShrinkContext => {
            Local::CustomProviderModelShrinkContext
        }
        SettingsMessage::CustomProviderModelResetLimits => Local::CustomProviderModelResetLimits,
        SettingsMessage::CustomProviderModelsShrinkContext => {
            Local::CustomProviderModelsShrinkContext
        }
        SettingsMessage::CustomProviderModelModalSave => Local::CustomProviderModelModalSave,
        SettingsMessage::CustomProviderModelRemove(v0) => Local::CustomProviderModelRemove(v0),
        SettingsMessage::CustomProviderModelEnabledToggled(v0, v1) => {
            Local::CustomProviderModelEnabledToggled(v0, v1)
        }
        SettingsMessage::CustomProviderModelFilterSelected(v0) => {
            Local::CustomProviderModelFilterSelected(v0)
        }
        SettingsMessage::CustomProviderModelsDiscover => Local::CustomProviderModelsDiscover,
        SettingsMessage::CustomProviderModelsDiscovered { provider_id, result } => {
            Local::CustomProviderModelsDiscovered { provider_id, result }
        }
        SettingsMessage::CustomProviderSave => Local::CustomProviderSave,
        SettingsMessage::CustomProviderSaveDone(directory, result) => {
            Local::CustomProviderSaveDone(directory, result)
        }
        SettingsMessage::PopularProviderRemove(v0) => Local::PopularProviderRemove(v0),
        SettingsMessage::PopularProvidersSaved(v0) => Local::PopularProvidersSaved(v0),
        SettingsMessage::ProviderCatalogOpen => Local::ProviderCatalogOpen,
        SettingsMessage::ProviderCatalogClose => Local::ProviderCatalogClose,
        SettingsMessage::ProviderCatalogQueryChanged(v0) => Local::ProviderCatalogQueryChanged(v0),
        SettingsMessage::ProviderCatalogLoaded(directory, result) => {
            Local::ProviderCatalogLoaded(directory, result)
        }
        SettingsMessage::ProviderCatalogAddToPopular(v0) => Local::ProviderCatalogAddToPopular(v0),
        _ => return Task::none(),
    };
    let use_model_catalog =
        app.provider_settings.directory == super::super::model_catalog_directory(app);
    let (task, effect) = desktop_settings_providers::provider_update::update(
        &mut app.provider_settings,
        use_model_catalog.then_some(&mut app.model_settings),
        crate::app::config::gateway_client_endpoint(),
        super::models::access(),
        app.account.active_account().is_some(),
        message,
    );
    let effect = match effect {
        Some(Effect::OpenBrowser(url)) => {
            if super::models::open_provider_authorization(&url) {
                Task::none()
            } else {
                let text = desktop_i18n::settings_models::connection_text::text(
                    app.general_settings.desktop_locale,
                    "无法打开授权浏览器",
                );
                app.show_warning_toast(text.to_string())
            }
        }
        Some(Effect::Warning(text)) => {
            app.show_warning_toast(text.display(app.general_settings.desktop_locale))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Some(Effect::SyncAccount) => super::managed_shiju::sync(app),
        #[cfg(target_arch = "wasm32")]
        Some(Effect::SyncAccount) => Task::none(),
        _ => Task::none(),
    };
    Task::batch([task.map(map), effect])
}
