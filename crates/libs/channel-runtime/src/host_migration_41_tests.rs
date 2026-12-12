use crate::manager::runtime_command::{parse_runtime_command, ChannelRuntimeCommand};
use crate::manager::health::classify_health_result;
use crate::manager::errors::is_context_window_overflow_error;
use crate::ChannelHealthState;
use channel_support::prompt::should_skip_memory_context_entry;
use model_types::ChatMessage;
use tool_types::{Tool, ToolResult};
use std::time::Duration;
use tempfile::TempDir;
fn channel_system_prompt(
    workspace: &std::path::Path, model: &str, tools: &[(&str, &str)],
    skills: &[agent_skills::Skill], timezone: runtime_time::zones::NamedTimeZone,
) -> String {
    channel_support::prompt::build_system_prompt_with_mode(workspace, model, tools, skills,
        false, agent_config::runtime_schema::SkillsPromptInjectionMode::Full, timezone, "")
}
use crate::prompt::build_runtime_tool_visibility_prompt;
fn make_workspace() -> TempDir {
    let tmp = TempDir::new().unwrap();
    std::fs::write(tmp.path().join("SOUL.md"), "# Soul\nBe helpful.").unwrap();
    std::fs::write(tmp.path().join("IDENTITY.md"), "# Identity\nName: VibeWindow").unwrap();
    std::fs::write(tmp.path().join("USER.md"), "# User\nName: Test User").unwrap();
    std::fs::write(tmp.path().join("AGENTS.md"), "# Agents\nFollow instructions.").unwrap();
    std::fs::write(tmp.path().join("TOOLS.md"), "# Tools\nUse shell carefully.").unwrap();
    std::fs::write(tmp.path().join("MEMORY.md"), "# Memory\nUser likes Rust.").unwrap();
    tmp
}


pub(crate) fn normalize_cached_channel_turns(turns: Vec<ChatMessage>) -> Vec<ChatMessage> {
    let mut normalized = Vec::with_capacity(turns.len());
    let mut expecting_user = true;

    for turn in turns {
        match (expecting_user, turn.role.as_str()) {
            (true, "user") => {
                normalized.push(turn);
                expecting_user = false;
            }
            (false, "assistant") => {
                normalized.push(turn);
                expecting_user = true;
            }
            (false, "user") | (true, "assistant") => {
                if let Some(last_turn) = normalized.last_mut()
                    && !turn.content.is_empty() {
                        if !last_turn.content.is_empty() {
                            last_turn.content.push_str("\n\n");
                        }
                        last_turn.content.push_str(&turn.content);
                    }
            }
            _ => {}
        }
    }

    normalized
}


mod history_management;
mod session_history;
mod system_prompt;
mod command_parsing;
mod health_supervisor;
mod tool_execution;
