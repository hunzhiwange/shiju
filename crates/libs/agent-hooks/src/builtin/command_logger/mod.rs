use async_trait::async_trait;
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::traits::HookHandler;
use tool_types::ToolResult;

pub const DEFAULT_COMMAND_AUDIT_CAPACITY: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CommandAuditEntry {
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub tool_name: String,
    pub duration_ms: u64,
    pub success: bool,
}

#[derive(Clone)]
pub struct CommandAuditStore {
    entries: Arc<Mutex<VecDeque<CommandAuditEntry>>>,
    capacity: usize,
}

impl CommandAuditStore {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: Arc::new(Mutex::new(VecDeque::with_capacity(capacity.max(1)))),
            capacity: capacity.max(1),
        }
    }

    pub fn entries(&self) -> Vec<CommandAuditEntry> {
        self.entries.lock().unwrap_or_else(|error| error.into_inner()).iter().cloned().collect()
    }

    fn push(&self, entry: CommandAuditEntry) {
        let mut entries = self.entries.lock().unwrap_or_else(|error| error.into_inner());
        if entries.len() == self.capacity {
            entries.pop_front();
        }
        entries.push_back(entry);
    }
}

impl Default for CommandAuditStore {
    fn default() -> Self {
        Self::new(DEFAULT_COMMAND_AUDIT_CAPACITY)
    }
}

pub struct CommandLoggerHook {
    audit_store: CommandAuditStore,
}

impl CommandLoggerHook {
    pub fn new() -> Self {
        Self::with_store(CommandAuditStore::default())
    }

    pub fn with_store(audit_store: CommandAuditStore) -> Self {
        Self { audit_store }
    }

    #[cfg(test)]
    pub fn entries(&self) -> Vec<CommandAuditEntry> {
        self.audit_store.entries()
    }
}

impl Default for CommandLoggerHook {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl HookHandler for CommandLoggerHook {
    fn name(&self) -> &str {
        "command-logger"
    }

    fn priority(&self) -> i32 {
        -50
    }

    async fn on_after_tool_call(&self, tool: &str, result: &ToolResult, duration: Duration) {
        let duration_ms = duration.as_millis().min(u128::from(u64::MAX)) as u64;
        let entry = CommandAuditEntry {
            timestamp: chrono::Utc::now(),
            tool_name: tool.to_string(),
            duration_ms,
            success: result.success,
        };

        tracing::info!(
            target: "shiju::tool_audit",
            hook = "command-logger",
            tool = entry.tool_name,
            duration_ms = entry.duration_ms,
            success = entry.success,
            "tool call completed"
        );

        self.audit_store.push(entry);
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
