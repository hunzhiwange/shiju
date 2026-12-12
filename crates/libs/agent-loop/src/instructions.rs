//! 代理循环指令构建模块
//!
//! 本模块负责为系统提示构建工具使用协议和 Bash 策略的指令文本。
//! 这些指令会被注入到 LLM 的系统提示中，指导模型如何正确调用工具以及遵守执行约束。

use tool_types::Tool;
use std::collections::BTreeSet;
use std::fmt::Write;

#[cfg(test)]
#[path = "instructions_tests.rs"]
mod instructions_tests;

/// 从工具注册表生成系统提示中的工具使用协议和初始可见工具列表。
pub fn build_tool_instructions(tools_registry: &[Box<dyn Tool>]) -> String {
    let specs: Vec<tool_types::ToolSpec> =
        tools_registry.iter().map(|tool| tool.spec()).collect();
    build_tool_instructions_from_specs(&specs)
}

/// 从授权注册规格构建初始可见工具的指令块。
pub fn build_tool_instructions_from_specs(
    tool_specs: &[tool_types::ToolSpec],
) -> String {
    build_exposed_tool_instructions(&initial_tool_specs(tool_specs.to_vec()))
}

/// Static prompts describe the first request. Later requests use the turn's discovery session.
pub fn initial_tool_specs(specs: Vec<tool_types::ToolSpec>) -> Vec<tool_types::ToolSpec> {
    tool_assembly::exposure::static_prompt_specs(specs)
}

/// Render a request's already-authorized exposure snapshot without resetting it.
pub fn build_exposed_tool_instructions(
    tool_specs: &[tool_types::ToolSpec],
) -> String {
    let mut instructions = String::new();

    instructions.push_str("\n## Tool Use Protocol\n\n");

    instructions.push_str("To use a tool, wrap a JSON object in  tum tags:\n\n");
    instructions.push_str("```\n<tool_call>\n{\"name\": \"tool_name\", \"arguments\": {\"param\": \"value\"}}\n</tool_call>\n```\n\n");

    instructions.push_str(
        "CRITICAL: Output actual <tool_call> tags—never describe steps or give examples.\n\n",
    );

    instructions.push_str(
        "When a tool is needed, emit a real call (not prose), for example:\n\
<tool_call>\n\
{\"name\":\"tool_name\",\"arguments\":{}}\n\
</tool_call>\n\n",
    );

    instructions.push_str("You may use multiple tool calls in a single response. ");
    instructions.push_str(
        "After tool execution, the runtime appends tool result messages to the conversation history. ",
    );
    instructions
        .push_str("Continue reasoning with those results until you can give a final answer.\n\n");

    instructions.push_str("### Available Tools\n\n");

    for tool in tool_specs {
        let _ = writeln!(
            instructions,
            "**{}**: {}\nParameters: `{}`\n",
            tool.id, tool.description, tool.input_schema
        );
    }

    instructions
}

/// 根据自治配置生成系统提示中的 Bash 执行约束。
pub fn build_shell_policy_instructions(
    autonomy: &config_security::AutonomyConfig,
) -> String {
    let mut instructions = String::new();

    instructions.push_str("\n## Bash Policy\n\n");
    instructions
        .push_str("When using the `bash` tool, follow these runtime constraints exactly.\n\n");

    let autonomy_label = match autonomy.level {
        agent_security::AutonomyLevel::ReadOnly => "read_only",
        agent_security::AutonomyLevel::Supervised => "supervised",
        agent_security::AutonomyLevel::Full => "full",
    };
    let _ = writeln!(instructions, "- Autonomy level: `{autonomy_label}`");

    if autonomy.level == agent_security::AutonomyLevel::ReadOnly {
        instructions.push_str(
            "- Bash execution is disabled in `read_only` mode. Do not emit bash tool calls.\n",
        );
        return instructions;
    }

    let normalized: BTreeSet<String> = autonomy
        .allowed_commands
        .iter()
        .map(|entry| entry.trim())
        .filter(|entry| !entry.is_empty())
        .map(ToOwned::to_owned)
        .collect();

    if normalized.contains("*") {
        instructions.push_str(
            "- Allowed commands: wildcard `*` is configured (any command name/path may be allowlisted).\n",
        );
    } else if normalized.is_empty() {
        instructions
            .push_str("- Allowed commands: none configured. Any shell command will be rejected.\n");
    } else {
        // 限制命令列表长度，控制提示词大小。
        const MAX_DISPLAY_COMMANDS: usize = 64;
        let shown: Vec<String> =
            normalized.iter().take(MAX_DISPLAY_COMMANDS).map(|cmd| format!("`{cmd}`")).collect();
        let hidden = normalized.len().saturating_sub(MAX_DISPLAY_COMMANDS);
        let _ = write!(instructions, "- Allowed commands: {}", shown.join(", "));
        if hidden > 0 {
            let _ = write!(instructions, " (+{hidden} more)");
        }
        instructions.push('\n');
    }

    if autonomy.level == agent_security::AutonomyLevel::Supervised
        && autonomy.require_approval_for_medium_risk
    {
        instructions.push_str(
            "- Medium-risk bash commands require explicit approval in `supervised` mode.\n",
        );
    }

    if autonomy.block_high_risk_commands {
        instructions.push_str(
            "- High-risk bash commands are blocked even when command names are allowed.\n",
        );
    }

    instructions.push_str(
        "- If a requested command is outside policy, choose allowed alternatives and explain the limitation.\n",
    );

    instructions
}
