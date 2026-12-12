//! 测试运行指令的合并顺序、空值处理与边界标记。
//! 工具协议和 Shell 策略分别覆盖排序、去重、截断与只读模式提示。

use super::*;
use tool_types::ToolSpec;
use async_trait::async_trait;

struct Testcov0095Tool;

#[async_trait]
impl Tool for Testcov0095Tool {
    fn name(&self) -> &str {
        "testcov_0095"
    }

    fn description(&self) -> &str {
        "tool registry coverage"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "input": { "type": "string" }
            }
        })
    }

    async fn execute(
        &self,
        _args: serde_json::Value,
    ) -> anyhow::Result<tool_types::ToolResult> {
        Ok(tool_types::ToolResult::default())
    }
}

fn tool_spec(id: &str) -> ToolSpec {
    ToolSpec {
        identity: vw_api_tools::ToolIdentity { namespace: None, name: id.into() },
        source: vw_api_tools::ToolSource::Builtin,
        exposure: vw_api_tools::ToolExposure::Direct,
        id: id.to_string(),
        display_name: id.to_string(),
        description: "desc".to_string(),
        input_schema: serde_json::json!({"type": "object"}),
        name: id.to_string(),
        parameters: serde_json::json!({"type": "object"}),
        aliases: Vec::new(),
        read_only: true,
        destructive: false,
        concurrency_safe: true,
        requires_user_interaction: false,
        strict: true,
    }
}

#[test]
fn static_instructions_leave_conditional_schemas_to_the_round() {
    let mut specs = [
        "file_read",
        "apply_patch",
        "bash",
        "tool_search",
        "memory_recall",
        "glob",
        "grep",
        "file_edit",
        "file_write",
    ]
    .map(tool_spec);
    let initial = build_tool_instructions_from_specs(&specs);
    for id in ["glob", "grep", "file_edit", "file_write"] {
        assert!(!initial.contains(&format!("**{id}**")));
    }
    assert!(initial.contains("**tool_search**"));
    specs[2].exposure = vw_api_tools::ToolExposure::Hidden;
    let fallback = build_tool_instructions_from_specs(&specs);
    assert!(fallback.contains("**glob**"));
    assert!(fallback.contains("**file_edit**"));
}

#[test]
fn tool_instructions_include_each_tool_spec() {
    let instructions = build_tool_instructions_from_specs(&[tool_spec("shell"), tool_spec("grep")]);

    assert!(instructions.contains("## Tool Use Protocol"));
    assert!(instructions.contains("**shell**"));
    assert!(instructions.contains("**grep**"));
}

#[test]
fn tool_instructions_can_be_built_from_registry_and_empty_specs() {
    let tools: Vec<Box<dyn Tool>> = vec![Box::new(Testcov0095Tool)];
    let from_registry = build_tool_instructions(&tools);
    let empty = build_tool_instructions_from_specs(&[]);

    assert!(from_registry.contains("**testcov_0095**"));
    assert!(from_registry.contains("tool registry coverage"));
    assert!(from_registry.contains(r#""input""#));
    assert!(empty.contains("## Tool Use Protocol"));
    assert!(empty.contains("### Available Tools"));
    assert!(!empty.contains("**testcov_0095**"));
}

#[test]
fn tool_instructions_emit_protocol_before_tool_specs() {
    let instructions = build_tool_instructions_from_specs(&[ToolSpec {
        identity: vw_api_tools::ToolIdentity::new(None, "search").unwrap(),
        source: vw_api_tools::ToolSource::Builtin,
        exposure: vw_api_tools::ToolExposure::Direct,
        id: "search".to_string(),
        display_name: "Search".to_string(),
        description: "find matching content".to_string(),
        input_schema: serde_json::json!({
            "type": "object",
            "required": ["query"],
            "properties": {
                "query": { "type": "string" }
            }
        }),
        name: "legacy_search".to_string(),
        parameters: serde_json::json!({"type": "null"}),
        aliases: vec!["s".to_string()],
        read_only: true,
        destructive: false,
        concurrency_safe: true,
        requires_user_interaction: false,
        strict: true,
    }]);

    let protocol_index = instructions.find("## Tool Use Protocol").unwrap();
    let tools_index = instructions.find("### Available Tools").unwrap();

    assert!(protocol_index < tools_index);
    assert!(instructions.contains("<tool_call>"));
    assert!(instructions.contains("**search**: find matching content"));
    assert!(instructions.contains(r#""required":["query"]"#));
    assert!(!instructions.contains("legacy_search"));
}

#[test]
fn shell_policy_deduplicates_and_sorts_allowed_commands() {
    let autonomy = config_security::AutonomyConfig {
        allowed_commands: vec!["git".to_string(), "  ls  ".to_string(), "git".to_string()],
        ..Default::default()
    };

    let instructions = build_shell_policy_instructions(&autonomy);

    assert!(instructions.contains("`git`"));
    assert!(instructions.contains("`ls`"));
}

#[test]
fn shell_policy_read_only_returns_disabled_message() {
    let autonomy = config_security::AutonomyConfig {
        level: agent_security::AutonomyLevel::ReadOnly,
        allowed_commands: vec!["git".to_string()],
        ..Default::default()
    };

    let instructions = build_shell_policy_instructions(&autonomy);

    assert!(instructions.contains("- Autonomy level: `read_only`"));
    assert!(instructions.contains("Bash execution is disabled"));
    assert!(!instructions.contains("Allowed commands:"));
}

#[test]
fn shell_policy_handles_wildcard_empty_and_risk_flags() {
    let wildcard = config_security::AutonomyConfig {
        level: agent_security::AutonomyLevel::Full,
        allowed_commands: vec!["*".to_string(), "git".to_string()],
        require_approval_for_medium_risk: false,
        block_high_risk_commands: false,
        ..Default::default()
    };
    let empty = config_security::AutonomyConfig {
        level: agent_security::AutonomyLevel::Full,
        allowed_commands: vec![" ".to_string()],
        require_approval_for_medium_risk: false,
        block_high_risk_commands: true,
        ..Default::default()
    };

    let wildcard_instructions = build_shell_policy_instructions(&wildcard);
    let empty_instructions = build_shell_policy_instructions(&empty);

    assert!(wildcard_instructions.contains("wildcard `*`"));
    assert!(!wildcard_instructions.contains("Medium-risk bash commands require"));
    assert!(!wildcard_instructions.contains("High-risk bash commands are blocked"));
    assert!(empty_instructions.contains("Allowed commands: none configured"));
    assert!(empty_instructions.contains("High-risk bash commands are blocked"));
}

#[test]
fn shell_policy_limits_displayed_allowed_commands() {
    let autonomy = config_security::AutonomyConfig {
        level: agent_security::AutonomyLevel::Supervised,
        allowed_commands: (0..66).map(|index| format!("cmd-{index:02}")).collect(),
        require_approval_for_medium_risk: true,
        block_high_risk_commands: false,
        ..Default::default()
    };

    let instructions = build_shell_policy_instructions(&autonomy);

    assert!(instructions.contains("`cmd-00`"));
    assert!(instructions.contains("`cmd-63`"));
    assert!(instructions.contains("(+2 more)"));
    assert!(!instructions.contains("`cmd-64`"));
    assert!(instructions.contains("Medium-risk bash commands require explicit approval"));
}

#[test]
fn shell_policy_full_mode_lists_commands_without_supervised_approval_note() {
    let autonomy = config_security::AutonomyConfig {
        level: agent_security::AutonomyLevel::Full,
        allowed_commands: vec!["  zsh  ".to_string(), "cargo".to_string()],
        require_approval_for_medium_risk: true,
        block_high_risk_commands: false,
        ..Default::default()
    };

    let instructions = build_shell_policy_instructions(&autonomy);
    let cargo_index = instructions.find("`cargo`").unwrap();
    let zsh_index = instructions.find("`zsh`").unwrap();

    assert!(instructions.contains("- Autonomy level: `full`"));
    assert!(cargo_index < zsh_index);
    assert!(instructions.contains("choose allowed alternatives"));
    assert!(!instructions.contains("Medium-risk bash commands require"));
    assert!(!instructions.contains("High-risk bash commands are blocked"));
}
