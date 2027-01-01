use crate::app::{App, Message};
use iced::Task;
pub(crate) use desktop_editor::persistence::EditorSettingsPatch;

pub(super) fn enqueue(app: &mut App, patch: EditorSettingsPatch) -> Task<Message> {
    #[cfg(not(target_arch = "wasm32"))]
    for field in patch.edited_fields() {
        app.note_startup_setting_edit(field);
    }
    app.preview_state.editor_config_persistence
        .enqueue(crate::app::config::gateway_client_endpoint(), patch)
        .map(|msg| Message::Editor(Box::new(msg)))
}

pub(super) fn save_complete(app: &mut App, result: Result<(), String>) -> Task<Message> {
    let next = app.preview_state.editor_config_persistence.save_complete().map(|msg| Message::Editor(Box::new(msg)));
    if result.is_err() {
        tracing::warn!(target: "vw_desktop", "failed to save editor settings");
        return Task::batch([next, app.show_localized_toast(crate::app::state::ToastKind::Error, "编辑器配置保存失败，请重试", vec![])]);
    }
    next
}
