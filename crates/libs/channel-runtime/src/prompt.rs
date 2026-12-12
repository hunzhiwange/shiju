use std::path::Path;
use model_types::ChatMessage;
use agent_skills as skills;
use tool_types::Tool;
use agent_loop::instructions::{build_exposed_tool_instructions, initial_tool_specs};

pub use channel_support::prompt::channel_model_request_model;

pub fn build_entrypoint_protocol_messages(instructions: &[session_engine::instruction::Resolved], skills: &[skills::Skill], skill_tool_enabled: bool, context_window_tokens: usize) -> Vec<ChatMessage> {
    let injection = session_engine::context_injection::assemble_agents_context(instructions, &[]);
    let agents_messages = injection.transient_messages.into_iter().map(|message| match message.role {
        session_engine::context_injection::ContextRole::System => ChatMessage::system(message.content),
    }).collect();
    channel_support::prompt::build_entrypoint_protocol_messages(agents_messages, skills, skill_tool_enabled, context_window_tokens)
}

pub use channel_support::prompt::build_channel_system_prompt;

pub fn build_runtime_tool_visibility_prompt(tools_registry: &[Box<dyn Tool>], excluded_tools: &[String], native_tools: bool) -> String {
    let specs = channel_support::prompt::filtered_tool_specs_for_runtime(tools_registry, excluded_tools);
    channel_support::prompt::build_runtime_tool_visibility_prompt(
        initial_tool_specs(specs), excluded_tools, native_tools, build_exposed_tool_instructions,
    )
}

pub use channel_support::prompt::should_skip_memory_context_entry;

pub use channel_support::prompt::build_memory_context;

pub fn build_system_prompt(
    workspace_dir: &std::path::Path,
    model_name: &str,
    tools: &[(&str, &str)],
    skills: &[skills::Skill],
    timezone: runtime_time::zones::NamedTimeZone,
) -> String {
    build_system_prompt_with_mode(
        workspace_dir,
        model_name,
        tools,
        skills,
        false,
        agent_config::runtime_schema::SkillsPromptInjectionMode::Full,
        timezone,
    )
}

pub fn build_system_prompt_with_mode(workspace_dir: &Path, model_name: &str, tools: &[(&str, &str)], skills: &[skills::Skill], native_tools: bool, skills_prompt_mode: agent_config::runtime_schema::SkillsPromptInjectionMode, timezone: runtime_time::zones::NamedTimeZone) -> String {
    channel_support::prompt::build_system_prompt_with_mode(workspace_dir, model_name, tools, skills, native_tools, skills_prompt_mode, timezone, agent_loop::prompt::multi_agent::recursive_orchestration_policy())
}
