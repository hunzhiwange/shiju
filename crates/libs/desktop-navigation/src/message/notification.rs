use crate::components::notification::Notification;
use desktop_ui_controls::toast::Toast;
use std::collections::HashMap;
use iced::widget::text_editor;

pub struct State<'a> {
    pub notifications: &'a mut Vec<Notification>,
    pub notification_editors: &'a mut HashMap<usize, text_editor::Content>,
    pub next_notification_id: &'a mut usize,
    pub copied_notification_id: &'a mut Option<usize>,
    pub notifications_expanded: &'a mut bool,
    pub active_toast: &'a mut Option<Toast>,
    pub desktop_locale: config_ui::DesktopLocale,
}
#[derive(Debug, Clone)]
pub enum NotificationMessage {
    Add(String),

    Copy(usize),

    Remove(usize),

    ToggleExpanded,

    ClearAll,

    EditorAction(usize, iced::widget::text_editor::Action),

    ResetCopied(usize),

    HideToast(usize),
}


pub fn update(app: State<'_>, message: NotificationMessage) -> Option<(usize, String)> {
    match message {
        NotificationMessage::Add(msg) => {
            let id = *app.next_notification_id;
            crate::components::notification::push_notification(
                app.notifications, app.next_notification_id, msg.clone(),
            );
            app.notification_editors
                .insert(id, iced::widget::text_editor::Content::with_text(&msg));
            None
        }
        NotificationMessage::Copy(id) => {
            let notification = app.notifications.iter().find(|notification| notification.id == id)?;
            *app.copied_notification_id = Some(id);
            Some((id, notification.render(desktop_i18n::I18n::new(app.desktop_locale))))
        }

        NotificationMessage::Remove(id) => {
            app.notifications.retain(|n| n.id != id);
            app.notification_editors.remove(&id);
            if *app.copied_notification_id == Some(id) {
                *app.copied_notification_id = None;
            }

            if app.notifications.is_empty() {
                *app.notifications_expanded = false;
            }
            None
        }
        NotificationMessage::ToggleExpanded => {
            *app.notifications_expanded = !*app.notifications_expanded;
            None
        }
        NotificationMessage::ClearAll => {
            app.notifications.clear();
            app.notification_editors.clear();
            *app.copied_notification_id = None;
            *app.notifications_expanded = false;
            None
        }
        NotificationMessage::EditorAction(id, action) => {
            if let Some(content) = app.notification_editors.get_mut(&id) {
                match action {
                    iced::widget::text_editor::Action::Edit(_) => {}
                    other => {
                        content.perform(other);
                    }
                }
            }
            None
        }
        NotificationMessage::ResetCopied(id) => {
            if *app.copied_notification_id == Some(id) {
                *app.copied_notification_id = None;
            }
            None
        }
        NotificationMessage::HideToast(id) => {
            if app.active_toast.as_ref().map(|toast| toast.id) == Some(id) {
                *app.active_toast = None;
            }
            None
        }
    }
}

#[cfg(test)]
#[path = "notification_tests.rs"]
mod tests;

pub struct OwnedState {
    pub notifications: Vec<Notification>,
    pub notifications_expanded: bool,
    pub next_notification_id: usize,
    pub notifications_scroll_id: iced::widget::Id,
    pub notification_editors: HashMap<usize, text_editor::Content>,
    pub copied_notification_id: Option<usize>,
}
impl OwnedState {
    pub fn new() -> Self {
        Self {
            notifications: Vec::new(),
            notifications_expanded: false,
            next_notification_id: 0,
            notifications_scroll_id: iced::widget::Id::new("notifications_scroll"),
            notification_editors: std::collections::HashMap::new(),
            copied_notification_id: None,
        }
    }
}

impl Default for OwnedState {
    fn default() -> Self {
        Self::new()
    }
}
