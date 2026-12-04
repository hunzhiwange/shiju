use anyhow::{Result, ensure};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Project status set by the user in the task pool.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkProjectStatus {
    #[default]
    Planned,
    InProgress,
    Paused,
    Completed,
    Cancelled,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkProjectPriority {
    #[default]
    None,
    Urgent,
    High,
    Medium,
    Low,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkProjectProperties {
    pub status: WorkProjectStatus,
    pub priority: WorkProjectPriority,
    pub lead: Option<String>,
    pub start_date: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
}

/// A single property edit. A null value clears the lead or date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "snake_case")]
pub enum WorkProjectPropertyChange {
    Status(WorkProjectStatus),
    Priority(WorkProjectPriority),
    Lead(Option<String>),
    StartDate(Option<NaiveDate>),
    DueDate(Option<NaiveDate>),
}

impl WorkProjectProperties {
    pub fn apply(mut self, change: WorkProjectPropertyChange) -> Result<Self> {
        match change {
            WorkProjectPropertyChange::Status(status) => self.status = status,
            WorkProjectPropertyChange::Priority(priority) => self.priority = priority,
            WorkProjectPropertyChange::Lead(lead) => {
                self.lead = lead.map(|lead| lead.trim().to_owned()).filter(|lead| !lead.is_empty());
            }
            WorkProjectPropertyChange::StartDate(date) => self.start_date = date,
            WorkProjectPropertyChange::DueDate(date) => self.due_date = date,
        }
        if let (Some(start), Some(due)) = (self.start_date, self.due_date) {
            ensure!(start <= due, "project due date must be on or after its start date");
        }
        Ok(self)
    }
}
