#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowPanelItem {
    pub uuid: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkflowPanel {
    pub items: Vec<WorkflowPanelItem>,
    pub selected: usize,
    pub error: Option<String>,
}
