use crate::app::{App, Message};
use desktop_ui_controls::toast as shared;
use iced::Element;
pub use shared::confirm_dialog;

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn cache_sync_retry_message(app: &App) -> Option<Message> {
    app.expert_hub
        .cache_sync
        .pending_retry_skill_id()
        .map(|_| Message::SkillHub(Box::new(crate::app::message::SkillHubMessage::RetrySkillCacheSync)))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn cache_sync_retry_message(_app: &App) -> Option<Message> {
    None
}

pub fn view(app: &App) -> Element<'static, Message> {
    shared::view_with_glass(
        app.toast_state.active_toast.as_ref(),
        app.general_settings.desktop_locale,
        cache_sync_retry_message(app),
        &app.appearance.glass_tokens,
    )
}

#[cfg(test)]
pub(crate) fn modal_with_feedback<'a>(
    app: &App,
    card: Container<'a, Message>,
) -> Container<'a, Message> {
    shared::modal_with_feedback(card, app.toast_state.active_toast.as_ref().map(|_| view(app)))
}

#[cfg(test)]
use iced::widget::Container;
