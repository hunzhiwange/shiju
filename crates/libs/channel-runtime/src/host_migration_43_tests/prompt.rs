use crate::prompt::*;
use model_types::ChatMessage;
use tool_types::{Tool, ToolResult};
use session_engine::instruction::{InstructionSource, Resolved};
use serde_json::{Value, json};

struct NamedTool(&'static str);

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl Tool for NamedTool {
    fn name(&self) -> &str {
        self.0
    }

    fn description(&self) -> &str {
        "unit test tool"
    }

    fn parameters_schema(&self) -> Value {
        json!({"type": "object"})
    }

    async fn execute(&self, _args: Value) -> anyhow::Result<ToolResult> {
        Ok(ToolResult { success: true, output: "ok".to_string(), error: None })
    }
}

#[test]
fn channel_system_prompt_keeps_cli_plain_when_no_context() {
    assert_eq!(build_channel_system_prompt("base", "cli", "", false), "base");
}

#[test]
fn channel_system_prompt_adds_delivery_visibility_and_delivery_context() {
    let prompt = build_channel_system_prompt("base", "telegram", "chat-1", false);

    assert!(prompt.starts_with("base\n\nWhen responding on Telegram:"));
    assert!(prompt.contains("Do not reveal raw tool names"));
    assert!(prompt.contains("channel=telegram"));
    assert!(prompt.contains(r#""to":"chat-1""#));
}

#[test]
fn channel_system_prompt_can_allow_explicit_execution_details() {
    let prompt = build_channel_system_prompt("", "discord", "", true);

    assert!(prompt.contains("the user explicitly requested command/tool details"));
    assert!(!prompt.contains("Channel context:"));
}

#[test]
fn channel_system_prompt_uses_visibility_as_root_for_unknown_non_cli_channel() {
    let prompt = build_channel_system_prompt("", "custom", "", false);

    assert!(prompt.starts_with("Execution visibility: run tools/functions in the background"));
    assert!(!prompt.starts_with("\n\n"));
    assert!(!prompt.contains("Channel context:"));
}

#[test]
fn channel_system_prompt_uses_delivery_instructions_when_base_is_empty() {
    let prompt = build_channel_system_prompt("", "whatsapp", "", false);

    assert!(prompt.starts_with("When responding on WhatsApp:"));
    assert!(prompt.contains("Do not reveal raw tool names"));
}

#[test]
fn entrypoint_context_all_external_paths_share_agents_skill_contract() {
    let instructions = vec![Resolved {
        filepath: "/workspace/AGENTS.md".to_string(),
        content: "Instructions from: /workspace/AGENTS.md\nFollow the project protocol."
            .to_string(),
        sources: vec![InstructionSource {
            filepath: "/workspace/AGENTS.md".to_string(),
            parent: None,
            conditions: Vec::new(),
        }],
        diagnostics: Vec::new(),
    }];
    let temp = tempfile::tempdir().unwrap();
    let skill_path = temp.path().join("SKILL.md");
    std::fs::write(&skill_path, "SKILL.md full body").unwrap();
    let skills = vec![agent_skills::Skill {
        location: Some(skill_path),
        name: "verify".to_string(),
        description: "Verify the completed work.".to_string(),
        ..agent_skills::Skill::default()
    }];

    let expected = build_entrypoint_protocol_messages(&instructions, &skills, true, 100_000);
    let channel = build_entrypoint_protocol_messages(&instructions, &skills, true, 100_000);
    let gateway = build_entrypoint_protocol_messages(&instructions, &skills, true, 100_000);
    let websocket = build_entrypoint_protocol_messages(&instructions, &skills, true, 100_000);
    let snapshot = |messages: &[ChatMessage]| {
        messages
            .iter()
            .map(|message| (message.role.as_str().to_string(), message.content.clone()))
            .collect::<Vec<_>>()
    };

    assert_eq!(snapshot(&channel), snapshot(&expected));
    assert_eq!(snapshot(&gateway), snapshot(&expected));
    assert_eq!(snapshot(&websocket), snapshot(&expected));
    assert_eq!(expected.len(), 2);
    assert_eq!(expected[0].role, "user");
    assert!(expected[0].content.contains("<available_skills>"));
    assert!(expected[0].content.contains("<name>verify</name>"));
    assert!(expected[1].content.contains("Follow the project protocol."));
    assert_eq!(expected[1].role, "system");
    assert!(!expected.iter().any(|message| message.content.contains("SKILL.md full body")));

    let simple_gateway = build_entrypoint_protocol_messages(&instructions, &skills, false, 100_000);
    assert_eq!(simple_gateway.len(), 1);
    assert_eq!(simple_gateway[0].role, "system");
    assert!(!simple_gateway[0].content.contains("<available_skills>"));
}


#[test]
fn channel_keeps_unspecified_model_empty() {
    assert_eq!(channel_model_request_model("channel-provider", ""), "");
    assert_eq!(
        channel_model_request_model("channel-provider", "selected"),
        "channel-provider/selected"
    );
}

#[test]
fn runtime_tool_visibility_matches_first_model_request() {
    let tools: Vec<Box<dyn Tool>> = vec![
        Box::new(NamedTool("tool_search")),
        Box::new(NamedTool("cron_list")),
        Box::new(NamedTool("move_workflow_step")),
    ];
    for native in [true, false] {
        let prompt = build_runtime_tool_visibility_prompt(&tools, &[], native);
        assert!(prompt.contains("- Allowed tools (1):"));
        assert!(prompt.contains("  - `tool_search`"));
        assert!(!prompt.contains("  - `cron_list`"));
        assert!(!prompt.contains("**cron_list**"));
        assert!(!prompt.contains("move_workflow_step"));
    }
}

#[test]
fn runtime_tool_visibility_sorts_filters_and_uses_native_protocol_text() {
    let tools: Vec<Box<dyn Tool>> = vec![
        Box::new(NamedTool("zeta")),
        Box::new(NamedTool("alpha")),
        Box::new(NamedTool("beta")),
    ];
    let prompt = build_runtime_tool_visibility_prompt(&tools, &["alpha".to_string()], true);

    assert!(prompt.contains("- Allowed tools (2):"));
    assert!(!prompt.contains("  - `alpha`"));
    assert!(prompt.find("`beta`").unwrap() < prompt.find("`zeta`").unwrap());
    assert!(prompt.contains("Excluded by runtime policy: alpha"));
    assert!(prompt.contains("native provider function-calling"));
    assert!(prompt.contains("Do not emit `<tool_call>` XML tags"));
}

#[test]
fn runtime_tool_visibility_reports_no_tools_and_xml_protocol() {
    let tools: Vec<Box<dyn Tool>> = Vec::new();
    let prompt = build_runtime_tool_visibility_prompt(&tools, &[], false);

    assert!(prompt.contains("- Allowed tools: (none)"));
    assert!(prompt.contains("Excluded by runtime policy: (none)"));
    assert!(prompt.contains("Tool Use Protocol"));
    assert!(prompt.contains("<tool_call>"));
}

#[test]
fn runtime_tool_visibility_xml_protocol_lists_sorted_tools_and_exclusions() {
    let tools: Vec<Box<dyn Tool>> = vec![
        Box::new(NamedTool("zeta")),
        Box::new(NamedTool("alpha")),
        Box::new(NamedTool("beta")),
    ];
    let prompt = build_runtime_tool_visibility_prompt(
        &tools,
        &["zeta".to_string(), "alpha".to_string()],
        false,
    );

    assert!(prompt.contains("- Allowed tools (1):"));
    assert!(prompt.contains("  - `beta`"));
    assert!(prompt.contains("Excluded by runtime policy: alpha, zeta"));
    assert!(prompt.contains("Tool Use Protocol"));
    assert!(prompt.contains("<tool_call>"));
}

#[test]
fn system_prompt_includes_tools_workspace_runtime_and_execution_style() {
    let temp = tempfile::tempdir().unwrap();
    let prompt = build_system_prompt_with_mode(
        temp.path(),
        "model-x",
        &[("read", "Read files")],
        &[],
        true,
        agent_config::runtime_schema::SkillsPromptInjectionMode::Compact,
        runtime_time::zones::SHANGHAI,
    );

    assert!(prompt.contains("## Tools"));
    assert!(prompt.contains("- **read**: Read files"));
    assert!(prompt.contains("## Execution Style"));
    assert!(prompt.contains("act immediately"));
    assert!(prompt.contains("Investigate only enough"));
    assert!(prompt.contains("Keep reasoning internal"));
    assert!(prompt.contains("Ask one concise question only"));
    assert!(prompt.contains("report the outcome and essential verification concisely"));
    assert!(prompt.contains("Working directory:"));
    assert!(prompt.contains("Model: model-x"));
    assert!(prompt.contains("## Channel Capabilities"));
}

#[test]
fn system_prompt_adds_default_multi_agent_policy_only_when_agent_tool_available() {
    let temp = tempfile::tempdir().unwrap();
    for native_tools in [true, false] {
        let with_agent_tool = build_system_prompt_with_mode(
            temp.path(),
            "model-x",
            &[("read", "Read files"), ("AgentTool", "Delegate work")],
            &[],
            native_tools,
            agent_config::runtime_schema::SkillsPromptInjectionMode::Compact,
            runtime_time::zones::SHANGHAI,
        );
        for expected in [
            "independent workstreams",
            "parallelism has clear benefit",
            "same turn",
            "ordering dependencies",
            "write sets",
            "overlapping writes",
            "finite attempt limit",
            "delegation depth and parallelism limits",
            "verify evidence and synthesize",
        ] {
            assert!(
                with_agent_tool.contains(expected),
                "missing '{expected}' in mode native_tools={native_tools}: {with_agent_tool}"
            );
        }

        let without_agent_tool = build_system_prompt_with_mode(
            temp.path(),
            "model-x",
            &[("read", "Read files")],
            &[],
            native_tools,
            agent_config::runtime_schema::SkillsPromptInjectionMode::Compact,
            runtime_time::zones::SHANGHAI,
        );
        assert!(!without_agent_tool.contains("not genuinely simple and single-step"));
        assert!(!without_agent_tool.contains("When uncertain whether a task is simple, delegate"));
    }
}

#[test]
fn system_prompt_teaches_event_driven_subagent_wait_and_synthesis() {
    let temp = tempfile::tempdir().unwrap();
    for native_tools in [true, false] {
        let with_agent_tool = build_system_prompt_with_mode(
            temp.path(),
            "model-x",
            &[("AgentTool", "Delegate work")],
            &[],
            native_tools,
            agent_config::runtime_schema::SkillsPromptInjectionMode::Compact,
            runtime_time::zones::SHANGHAI,
        );
        for expected in [
            "`launch` or `spawn`",
            "Continue useful parent work",
            "`run`",
            "`status`",
            "`wait`",
            "terminal state",
            "timeout",
            "still running",
            "`stop`",
            "Do not claim",
            "verify",
            "synthesize",
        ] {
            assert!(
                with_agent_tool.contains(expected),
                "missing '{expected}' in mode native_tools={native_tools}: {with_agent_tool}"
            );
        }

        let without_agent_tool = build_system_prompt_with_mode(
            temp.path(),
            "model-x",
            &[("read", "Read files")],
            &[],
            native_tools,
            agent_config::runtime_schema::SkillsPromptInjectionMode::Compact,
            runtime_time::zones::SHANGHAI,
        );
        assert!(!without_agent_tool.contains("Continue useful parent work"));
        assert!(!without_agent_tool.contains("still running"));
    }
}

#[test]
fn system_prompt_default_wrapper_uses_xml_task_text() {
    let temp = tempfile::tempdir().unwrap();
    let prompt = build_system_prompt(
        temp.path(),
        "model-y",
        &[],
        &[],
        runtime_time::zones::SHANGHAI,
    );

    assert!(prompt.contains("emit the actual <tool_call> before any explanation"));
    assert!(prompt.contains("Model: model-y"));
}

#[test]
fn system_prompt_with_compact_skill_mode_excludes_static_skill_content() {
    let temp = tempfile::tempdir().unwrap();
    let skill = agent_skills::Skill {
        name: "do-task-plans".to_string(),
        description: "executes task plans".to_string(),
        version: "1.0.0".to_string(),
        author: None,
        tags: Vec::new(),
        tools: Vec::new(),
        prompts: vec!["follow the written task plan".to_string()],
        location: Some(temp.path().join("skills/do-task-plans/SKILL.md")),
        ..agent_skills::Skill::default()
    };
    let prompt = build_system_prompt_with_mode(
        temp.path(),
        "model-z",
        &[],
        &[skill],
        false,
        agent_config::runtime_schema::SkillsPromptInjectionMode::Compact,
        runtime_time::zones::SHANGHAI,
    );

    assert!(!prompt.contains("## Tools"));
    assert!(!prompt.contains("## Available Skills"));
    assert!(!prompt.contains("do-task-plans"));
    assert!(!prompt.contains("skills/do-task-plans/SKILL.md"));
}
