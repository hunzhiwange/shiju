#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotificationPriority {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TuiNotification {
    pub id: String,
    pub message: String,
    pub priority: NotificationPriority,
    pub created_ms: u64,
    pub expires_ms: Option<u64>,
    pub persistent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NotificationStore {
    pub items: Vec<TuiNotification>,
    pub suppressed_dialogs: usize,
}
