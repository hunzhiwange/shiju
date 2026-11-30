use super::messages::MemoryMessage;
use super::messages::SettingsMessage;
use crate::app::{App, Message};
use desktop_settings_memory::memory_update as domain;
use iced::Task;
pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
    let SettingsMessage::Memory(message) = message else {
        return Task::none();
    };
    if matches!(&message, MemoryMessage::SaveBackend) {
        return save_backend(app);
    }
    if matches!(
        &message,
        MemoryMessage::BackendChanged(_)
            | MemoryMessage::QdrantUrlChanged(_)
            | MemoryMessage::QdrantCollectionChanged(_)
            | MemoryMessage::QdrantApiKeyChanged(_)
    ) {
        if app.storage_settings.saving {
            return Task::none();
        }
        app.storage_settings.save_error = None;
    }
    let effect = domain::update(&mut app.memory_settings, message);
    if effect == domain::Effect::ClearEmbeddingRouteFeedback {
        app.embedding_routes_settings.save_error = None;
        app.embedding_routes_settings.save_success = false;
    }
    if effect != domain::Effect::Persist {
        return Task::none();
    }
    let config = domain::config(&app.memory_settings);
    crate::app::config::spawn_gateway_task("memory", async move {
        let mut fields = serde_json::to_value(config).map_err(|error| error.to_string())?;
        if let Some(fields) = fields.as_object_mut() {
            fields.remove("backend");
            fields.remove("qdrant");
        }
        crate::app::config::patch_full_agent_config_async(serde_json::json!({ "memory": fields }))
            .await
    })
}

pub(super) fn save_backend(app: &mut App) -> Task<Message> {
    if app.storage_settings.saving {
        return Task::none();
    }

    let memory = domain::config(&app.memory_settings);
    let mut patch = serde_json::json!({
        "memory": { "backend": memory.backend },
        "storage": { "provider": { "config": { "provider": "" } } }
    });

    match app.memory_settings.backend.as_str() {
        "postgres" | "mariadb" => {
            let Some(storage) = desktop_settings_memory::storage_update::prepare_save(
                &mut app.storage_settings,
                desktop_settings_memory::messages::StorageMessage::Save,
            ) else {
                return Task::none();
            };
            patch["storage"]["provider"]["config"] = serde_json::json!(storage.provider.config);
        }
        "qdrant" => patch["memory"]["qdrant"] = serde_json::json!(memory.qdrant),
        _ => {}
    }

    app.storage_settings.saving = true;
    app.storage_settings.save_error = None;
    crate::app::config::spawn_gateway_task("memory_storage", async move {
        crate::app::config::patch_full_agent_config_async(patch).await
    })
}

pub(super) fn backend_saved(app: &mut App, result: Result<(), String>) -> Task<Message> {
    app.storage_settings.saving = false;
    match result {
        Ok(()) => app.show_localized_toast(
            crate::app::state::ToastKind::Success,
            "记忆存储设置已保存。重启网关后完全生效。",
            vec![],
        ),
        Err(error) => {
            app.storage_settings.save_error = Some(error);
            Task::none()
        }
    }
}
#[cfg(test)]
#[path = "memory_tests.rs"]
mod memory_tests;
