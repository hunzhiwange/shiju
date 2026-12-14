use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanTasksDocument {
    pub plan_dir: String,
    pub tasks: Vec<PlanTaskEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanTaskEntry {
    #[serde(deserialize_with = "deserialize_task_id")]
    pub id: String,
    pub title: String,
    pub file: String,
    pub batch: u32,
    #[serde(default)]
    pub depends_on_batches: Vec<u32>,
    pub status: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum TaskId {
    String(String),
    Signed(i64),
    Unsigned(u64),
}

fn deserialize_task_id<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    TaskId::deserialize(deserializer).map(|id| match id {
        TaskId::String(value) => value,
        TaskId::Signed(value) => value.to_string(),
        TaskId::Unsigned(value) => value.to_string(),
    })
}

pub fn parse_tasks_json(content: &str) -> Result<PlanTasksDocument, String> {
    serde_json::from_str(content).map_err(|error| format!("解析 tasks.json 失败: {error}"))
}

pub fn load_tasks_json(path: &Path) -> Result<PlanTasksDocument, String> {
    let content = fs::read_to_string(path)
        .map_err(|error| format!("读取 tasks.json 失败 ({}): {error}", path.display()))?;
    parse_tasks_json(&content)
}
