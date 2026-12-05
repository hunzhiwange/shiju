// 验证记忆后端、保留策略与嵌入参数的规范化和钳制。

use super::*;
use crate::app::App;
use crate::app::state::MemorySettingsTab;

fn app() -> App {
    App::new().0
}

fn has_scheduled_action(task: Task<Message>) -> bool {
    task.units() > 0
}

fn apply(app: &mut App, message: MemoryMessage) {
    let _ = update(app, SettingsMessage::Memory(message));
}

#[test]
fn update_ignores_unrelated_messages() {
    let mut app = app();
    app.memory_settings.backend = "postgres".to_string();
    app.memory_settings.save_error = Some("old".to_string());

    let _ = update(&mut app, SettingsMessage::ToggleSettingsSidebar);
    assert_eq!(app.memory_settings.backend, "postgres");
    assert_eq!(app.memory_settings.save_error.as_deref(), Some("old"));
}

#[test]
fn embedding_routes_selection_clears_cross_domain_feedback() {
    let mut app = app();
    app.embedding_routes_settings.save_error = Some(("route error".to_string()).into());
    app.embedding_routes_settings.save_success = true;
    apply(&mut app, MemoryMessage::TabSelected(MemorySettingsTab::EmbeddingRoutes));
    assert!(app.embedding_routes_settings.save_error.is_none());
    assert!(!app.embedding_routes_settings.save_success);
}


#[test]
fn memory_backend_changes_remain_drafts_until_save() {
    let mut app = app();
    app.memory_settings.active_tab = MemorySettingsTab::Storage;

    let edit_task = update(
        &mut app,
        SettingsMessage::Memory(MemoryMessage::BackendChanged("postgres".to_string())),
    );
    assert!(!has_scheduled_action(edit_task));
    assert_eq!(app.memory_settings.active_tab, MemorySettingsTab::Storage);

    let save_task = update(&mut app, SettingsMessage::Memory(MemoryMessage::SaveBackend));
    assert!(has_scheduled_action(save_task));
    assert!(app.storage_settings.saving);

    let refresh_task = update(&mut app, SettingsMessage::Memory(MemoryMessage::Refresh));
    assert!(!has_scheduled_action(refresh_task));

    let unrelated_task = update(&mut app, SettingsMessage::ToggleSettingsSidebar);
    assert!(!has_scheduled_action(unrelated_task));
}
