use serde::{Deserialize, Serialize};

pub type LegacyTodo = Todo;

#[derive(Debug, Clone, Serialize, Deserialize, Hash)]
pub struct Todo {
    pub content: String,
    #[serde(default = "default_todo_status")]
    pub status: String,
    #[serde(default = "default_todo_priority")]
    pub priority: String,
    #[serde(deserialize_with = "de_string_or_number")]
    pub id: String,
}

pub fn de_string_or_number<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(deserializer)?;
    match v {
        serde_json::Value::String(s) => Ok(s),
        serde_json::Value::Number(n) => Ok(n.to_string()),
        _ => Err(serde::de::Error::custom("期望字符串或数字")),
    }
}

pub fn de_opt_string_or_number<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(deserializer)?;
    match v {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::String(s) => Ok(Some(s)),
        serde_json::Value::Number(n) => Ok(Some(n.to_string())),
        _ => Err(serde::de::Error::custom("期望字符串或数字")),
    }
}

pub fn default_todo_status() -> String {
    "pending".to_string()
}

pub fn default_todo_priority() -> String {
    "medium".to_string()
}

#[cfg(test)]
#[path = "todo_tests.rs"]
mod todo_tests;
