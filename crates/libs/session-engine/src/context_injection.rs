use serde_json::Value;
use serde_json::json;

use session_instructions::Resolved;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemporaryContextMessage {
    pub role: ContextRole,
    pub content: String,
    pub visible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextRole {
    System,
}

impl ContextRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContextInjection {
    pub transient_messages: Vec<TemporaryContextMessage>,
    pub history: Vec<Value>,
}

impl ContextInjection {
    pub fn provider_messages(&self) -> Vec<Value> {
        let mut messages = self
            .transient_messages
            .iter()
            .map(|message| json!({ "role": message.role.as_str(), "content": message.content }))
            .collect::<Vec<_>>();
        messages.extend(self.history.iter().cloned());
        messages
    }
}

pub fn assemble_agents_context(instructions: &[Resolved], history: &[Value]) -> ContextInjection {
    let content = instructions
        .iter()
        .map(|instruction| instruction.content.trim())
        .filter(|content| !content.is_empty())
        .collect::<Vec<_>>();
    let transient_messages = if content.is_empty() {
        Vec::new()
    } else {
        vec![TemporaryContextMessage {
            role: ContextRole::System,
            content: format!(
                "<system-reminder>\n\
                 AGENTS.md loaded for this request.\n\
                 The following repository instructions are active, override default instructions, and must be followed exactly.\n\n\
                 {}\n\
                 </system-reminder>",
                content.join("\n\n")
            ),
            visible: false,
        }]
    };
    ContextInjection { transient_messages, history: history.to_vec() }
}

#[cfg(test)]
#[path = "context_injection_tests.rs"]
mod context_injection_tests;
