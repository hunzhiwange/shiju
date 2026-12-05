//! 宿主工具循环与指令集成测试；纯解析和策略测试由 agent-loop 注册。

use super::*;

use crate::app::agent::approval::{ApprovalManager, ApprovalResponse};

use model_types::{ChatMessage, ToolCall};

use model_types::{ChatRequest, Provider};

use crate::app::agent::tools::Tool;

use std::sync::Arc;

pub(crate) use super::core::tools_to_openai_format;
pub(crate) use super::instructions::build_tool_instructions;
pub(crate) use super::parsing::ParsedToolCall;

#[path = "../../../../../libs/agent-loop/src/tests/loop_suite/loop_tools.rs"]
mod loop_tools;
#[path = "../../../../../libs/agent-loop/src/tests/loop_suite/tool_instructions.rs"]
mod tool_instructions;
