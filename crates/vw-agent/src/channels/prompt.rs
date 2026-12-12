use super::*;
pub use channel_runtime::prompt::*;

pub fn build_workspace_protocol_messages(
    workspace_dir: &Path,
    skills: &[skills::Skill],
    skill_tool_enabled: bool,
    context_window_tokens: usize,
) -> Vec<ChatMessage> {
    let system = crate::session::prompt::system_with_metadata(None, workspace_dir.to_str());
    build_entrypoint_protocol_messages(
        system.instruction_context(),
        skills,
        skill_tool_enabled,
        context_window_tokens,
    )
}
