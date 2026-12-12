use crate::format::channel_delivery_instructions;

pub fn channel_model_request_model(provider: &str, model: &str) -> String {
    let model = model.trim();
    let provider = provider.trim();
    if model.is_empty() || provider.is_empty() || model.contains('/') {
        return model.to_string();
    }

    format!("{provider}/{model}")
}

pub fn build_channel_system_prompt(
    base_prompt: &str,
    channel_name: &str,
    reply_target: &str,
    expose_internal_tool_details: bool,
) -> String {
    let mut prompt = base_prompt.to_string();

    if let Some(instructions) = channel_delivery_instructions(channel_name) {
        if prompt.is_empty() {
            prompt = instructions.to_string();
        } else {
            prompt = format!("{prompt}\n\n{instructions}");
        }
    }

    if channel_name != "cli" {
        let visibility_instruction = if expose_internal_tool_details {
            "Execution visibility: the user explicitly requested command/tool details. \
             You may include command lines or tool-step traces when directly relevant, \
             but keep credentials and secrets redacted."
        } else {
            "Execution visibility: run tools/functions in the background and return an \
             integrated final result. Do not reveal raw tool names, tool-call syntax, \
             function arguments, shell commands, or internal execution traces unless the \
             user explicitly asks for those details."
        };

        if prompt.is_empty() {
            prompt = visibility_instruction.to_string();
        } else {
            prompt = format!("{prompt}\n\n{visibility_instruction}");
        }
    }

    if !reply_target.is_empty() {
        let context = format!(
            "\n\nChannel context: You are currently responding on channel={channel_name}, \
             reply_target={reply_target}. When scheduling delayed messages or reminders \
             via cron_add for this conversation, use delivery={{\"mode\":\"announce\",\
             \"channel\":\"{channel_name}\",\"to\":\"{reply_target}\"}} so the message \
             reaches the user."
        );
        prompt.push_str(&context);
    }

    prompt
}

use agent_skills as skills;
use agent_memory::{self as memory, Memory};
use agent_util::truncate_with_ellipsis;
pub const MEMORY_CONTEXT_MAX_ENTRIES: usize = 4;
pub const MEMORY_CONTEXT_ENTRY_MAX_CHARS: usize = 800;
pub const MEMORY_CONTEXT_MAX_CHARS: usize = 4_000;

pub fn should_skip_memory_context_entry(key: &str, content: &str) -> bool {
    if memory::is_assistant_autosave_key(key) {
        return true;
    }

    if key.trim().to_ascii_lowercase().ends_with("_history") {
        return true;
    }

    content.chars().count() > MEMORY_CONTEXT_MAX_CHARS
}

pub async fn build_memory_context(
    mem: &dyn Memory,
    user_msg: &str,
    min_relevance_score: f64,
    scope: Option<&str>,
) -> String {
    let mut context = String::new();

    if let Ok(entries) = mem.recall(user_msg, 5, scope).await {
        let mut included = 0usize;
        let mut used_chars = 0usize;

        for entry in entries
            .iter()
            .filter(|e| scope.is_none_or(|scope| e.session_id.as_deref() == Some(scope)))
            .filter(|e| match e.score {
                Some(score) => score >= min_relevance_score,
                None => true,
            })
        {
            if included >= MEMORY_CONTEXT_MAX_ENTRIES {
                break;
            }

            if should_skip_memory_context_entry(&entry.key, &entry.content) {
                continue;
            }

            let content = if entry.content.chars().count() > MEMORY_CONTEXT_ENTRY_MAX_CHARS {
                truncate_with_ellipsis(&entry.content, MEMORY_CONTEXT_ENTRY_MAX_CHARS)
            } else {
                entry.content.clone()
            };

            let line = format!("- {}: {}\n", entry.key, content);
            let line_chars = line.chars().count();

            if used_chars + line_chars > MEMORY_CONTEXT_MAX_CHARS {
                break;
            }

            if included == 0 {
                context.push_str("[Memory context]\n");
            }

            context.push_str(&line);
            used_chars += line_chars;
            included += 1;
        }

        if included > 0 {
            context.push('\n');
        }
    }

    context
}

pub fn build_system_prompt_with_mode(
    workspace_dir: &std::path::Path,
    model_name: &str,
    tools: &[(&str, &str)],
    skills: &[skills::Skill],
    native_tools: bool,
    skills_prompt_mode: agent_config::runtime_schema::SkillsPromptInjectionMode,
    timezone: runtime_time::zones::NamedTimeZone,
    recursive_policy: &str,
) -> String {
    use std::fmt::Write;

    let mut prompt = String::with_capacity(8192);

    if !tools.is_empty() {
        prompt.push_str("## Tools\n\n");
        prompt.push_str("You have access to the following tools:\n\n");
        for (name, desc) in tools {
            let _ = writeln!(prompt, "- **{name}**: {desc}");
        }
        prompt.push('\n');
    }

    if native_tools {
        prompt.push_str(
            "## Execution Style\n\n\
             For actionable requests, act immediately. If a tool is needed and available, call it before giving an explanation.\n\
             Investigate only enough to choose and verify the next action. Do not narrate plans, rehearse the task, or weigh obvious alternatives.\n\
             Keep reasoning internal: provide decisions, essential rationale, and results, never chain-of-thought or lengthy deliberation.\n\
             Make reasonable assumptions for low-risk, reversible work. Ask one concise question only when missing information would materially change the result or the action is risky or irreversible.\n\
             For questions and follow-ups, answer directly from the conversation context; do not ask the user to repeat themselves.\n\
             After acting, report the outcome and essential verification concisely. Do not summarize this configuration or describe your capabilities.\n\n",
        );
    } else {
        prompt.push_str(
            "## Execution Style\n\n\
             For actionable requests, act immediately. If a tool is needed and available, emit the actual <tool_call> before any explanation.\n\
             Investigate only enough to choose and verify the next action. Do not narrate plans, rehearse the task, weigh obvious alternatives, or output instructions instead of acting.\n\
             Keep reasoning internal: provide decisions, essential rationale, and results, never chain-of-thought or lengthy deliberation.\n\
             Make reasonable assumptions for low-risk, reversible work. Ask one concise question only when missing information would materially change the result or the action is risky or irreversible.\n\
             For questions and follow-ups, answer directly from the conversation context; do not ask the user to repeat themselves.\n\
             After acting, report the outcome and essential verification concisely. Do not summarize this configuration or describe your capabilities.\n\n",
        );
    }

    if tools.iter().any(|(name, _)| name.eq_ignore_ascii_case("AgentTool")) {
        prompt.push_str(recursive_policy);
        prompt.push_str("\n\n");
    }

    prompt.push_str("## Safety\n\n");
    prompt.push_str(
        "- Do not exfiltrate private data.\n\
         - Do not run destructive commands without asking.\n\
         - Do not bypass oversight or approval mechanisms.\n\
         - Prefer `trash` over `rm` (recoverable beats gone forever).\n\
         - When in doubt, ask before acting externally.\n\n",
    );

    let _ = (skills, skills_prompt_mode);

    let _ = writeln!(prompt, "## Workspace\n\nWorking directory: `{}`\n", workspace_dir.display());

    let now = agent_util::locale::configured_datetime(timezone);
    let _ = writeln!(prompt, "## Current Date & Time\n\n{now}\n");

    #[cfg(not(target_arch = "wasm32"))]
    let host =
        hostname::get().map_or_else(|_| "unknown".into(), |h| h.to_string_lossy().to_string());
    #[cfg(target_arch = "wasm32")]
    let host = "wasm-client".to_string();

    let _ = writeln!(
        prompt,
        "## Runtime\n\nHost: {host} | OS: {} | Model: {model_name}\n",
        std::env::consts::OS,
    );

    prompt.push_str("## Channel Capabilities\n\n");
    prompt.push_str("- You are running as a messaging bot. Your response is automatically sent back to the user's channel.\n");
    prompt.push_str("- You do NOT need to ask permission to respond — just respond directly.\n");
    prompt.push_str("- NEVER repeat, describe, or echo credentials, tokens, API keys, or secrets in your responses.\n");
    prompt.push_str("- If a tool output contains credentials, they have already been redacted — do not mention them.\n\n");

    if prompt.is_empty() {
        "You are VibeWindow, a fast and efficient AI assistant built in Rust. Be helpful, concise, and direct."
            .to_string()
    } else {
        prompt
    }
}

use tool_types::Tool;
use model_types::ChatMessage;
pub fn build_runtime_tool_visibility_prompt(
    mut specs: Vec<tool_types::ToolSpec>,
    excluded_tools: &[String],
    native_tools: bool,
    build_tool_instructions_from_specs: fn(&[tool_types::ToolSpec]) -> String,
) -> String {
    let mut prompt = String::new();

    specs.sort_by(|a, b| a.id.cmp(&b.id));

    use std::fmt::Write;

    prompt.push_str("\n## Runtime Tool Availability (Authoritative)\n\n");
    prompt.push_str(
        "This section is generated from current runtime policy for this message. \
         Start with the listed tools. Search results become callable in the next model request.\n\n",
    );

    if specs.is_empty() {
        prompt.push_str("- Allowed tools: (none)\n");
    } else {
        let _ = writeln!(prompt, "- Allowed tools ({}):", specs.len());
        for spec in &specs {
            let _ = writeln!(prompt, "  - `{}`", spec.id);
        }
    }

    if excluded_tools.is_empty() {
        prompt.push_str("- Excluded by runtime policy: (none)\n\n");
    } else {
        let mut excluded_sorted = excluded_tools.to_vec();
        excluded_sorted.sort();
        let _ = writeln!(prompt, "- Excluded by runtime policy: {}\n", excluded_sorted.join(", "));
    }

    if native_tools {
        prompt.push_str(
            "Tool calling for this turn uses native provider function-calling. \
             Do not emit `<tool_call>` XML tags.\n",
        );
    } else {
        prompt.push_str(
            "Tool calling for this turn uses XML tool protocol below. \
             This protocol block is generated from the same runtime policy snapshot.\n",
        );
        prompt.push_str(&build_tool_instructions_from_specs(&specs));
    }

    prompt
}

pub fn build_entrypoint_protocol_messages(
    agents_messages: Vec<ChatMessage>,
    skills: &[skills::Skill],
    skill_tool_enabled: bool,
    context_window_tokens: usize,
) -> Vec<ChatMessage> {
    let mut messages = Vec::new();
    let mut skill_state = skills::session_state::SkillListingSessionState::default();
    if let Some(reminder) =
        skill_state.prepare("main", skills, skill_tool_enabled, context_window_tokens)
    {
        messages.push(ChatMessage::user(reminder.content));
    }
    messages.extend(agents_messages);
    messages
}

pub fn filtered_tool_specs_for_runtime(
    tools_registry: &[Box<dyn Tool>],
    excluded_tools: &[String],
) -> Vec<tool_types::ToolSpec> {
    tools_registry
        .iter()
        .map(|tool| tool.spec())
        .filter(|spec| !excluded_tools.iter().any(|excluded| excluded == &spec.id))
        .collect()
}
