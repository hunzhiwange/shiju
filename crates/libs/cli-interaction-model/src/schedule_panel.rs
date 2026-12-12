#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulePanelItem {
    pub id: String,
    pub name: String,
    pub schedule: String,
    pub next_run: String,
    pub last_status: Option<String>,
    pub enabled: bool,
    pub history: Vec<String>,
    pub history_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SchedulePanel {
    pub items: Vec<SchedulePanelItem>,
    pub selected: usize,
    pub error: Option<String>,
}
