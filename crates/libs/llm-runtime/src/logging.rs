use agent_log as log;
use serde_json::{Map, Value};
use std::sync::LazyLock;

pub static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("llm".to_string()));
        m
    }))
});

#[cfg(test)]
#[path = "logging_tests.rs"]
mod logging_tests;
