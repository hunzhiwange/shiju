//! 在 XML 和 Provider 原生工具调用之间适配响应、工具结果和对话历史。

use model_types::{ChatMessage, ChatResponse, ConversationMessage, ToolResultMessage};
use tool_types::{Tool, ToolSpec};
use serde_json::Value;
use std::fmt::Write;

/// 模型请求执行的工具调用。
#[derive(Debug, Clone)]
pub struct ParsedToolCall {
    /// 工具名称
    pub name: String,
    /// 工具参数（JSON 格式）
    pub arguments: Value,
    /// 工具调用 ID（原生 API 模式使用）
    pub tool_call_id: Option<String>,
}

/// 工具执行的输出与状态。
#[derive(Debug, Clone)]
pub struct ToolExecutionResult {
    /// 工具名称
    pub name: String,
    /// 工具输出内容
    pub output: String,
    /// 执行是否成功
    pub success: bool,
    /// 工具调用 ID
    pub tool_call_id: Option<String>,
}

/// 工具调用的解析和消息转换接口，由 XML 与原生 API 模式分别实现。
pub trait ToolDispatcher: Send + Sync {
    /// 从模型响应中分离文本与工具调用。
    fn parse_response(&self, response: &ChatResponse) -> (String, Vec<ParsedToolCall>);

    /// 将工具结果格式化为后续对话消息。XML 模式使用用户消息，原生模式使用工具结果消息。
    fn format_results(&self, results: &[ToolExecutionResult]) -> ConversationMessage;

    /// 生成工具使用协议与工具列表。原生模式由 Provider 接收工具规范。
    fn prompt_instructions(&self, tools: &[Box<dyn Tool>]) -> String;

    /// 将对话历史转换为 Provider 消息。
    fn to_provider_messages(&self, history: &[ConversationMessage]) -> Vec<ChatMessage>;

    /// 判断请求是否需要附带工具规范。XML 模式通过提示词提供工具定义。
    fn should_send_tool_specs(&self) -> bool;
}

/// XML 格式工具调度器
///
/// 使用 XML 标签格式来包装工具调用请求和结果。
/// 适用于不支持原生 function calling 的 Provider 或需要自定义工具格式的场景。
///
/// # 工具调用格式
///
/// 工具调用使用 `<tool_call_result>` 标签包装 JSON 对象：
///
/// ```xml
/// <tool_call_result>
/// {"name": "get_weather", "arguments": {"city": "北京"}}
/// </tool_call_result>
/// ```
///
/// # 兼容性
///
/// 自动兼容多种标签变体：
/// - `<toolcall>...</toolcall>`
/// - `<tool-call>...</tool-call>`
/// - `<invoke>...</invoke>`
/// - `<tool_call_result>...</tool_call_result>`
///
/// # 示例
///
/// ```ignore
/// let dispatcher = XmlToolDispatcher::default();
/// let (text, calls) = dispatcher.parse_response(&response);
/// ```
#[derive(Default)]
pub struct XmlToolDispatcher;

impl XmlToolDispatcher {
    /// 从文本中提取 XML 标签包裹的工具调用。
    fn parse_xml_tool_calls(response: &str) -> (String, Vec<ParsedToolCall>) {
        let mut text_parts = Vec::new();
        let mut calls = Vec::new();

        // 兼容模型输出的多种工具调用标签别名。
        let normalized = response
            .replace("<tool_call>", "<tool_call_result>")
            .replace("</tool_call>", "</tool_call_result>")
            .replace("<toolcall>", "<tool_call_result>")
            .replace("</toolcall>", "</tool_call_result>")
            .replace("<tool-call>", "<tool_call_result>")
            .replace("</tool-call>", "</tool_call_result>")
            .replace("<invoke>", "<tool_call_result>")
            .replace("</invoke>", "</tool_call_result>");

        let mut remaining = normalized.as_str();

        while let Some(start) = remaining.find("<tool_call_result>") {
            let before = &remaining[..start];
            if !before.trim().is_empty() {
                text_parts.push(before.trim().to_string());
            }

            if let Some(end) = remaining[start..].find("</tool_call_result>") {
                let inner = &remaining[start + 18..start + end];
                match serde_json::from_str::<Value>(inner.trim()) {
                    Ok(parsed) => {
                        let name =
                            parsed.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                        if name.is_empty() {
                            remaining = &remaining[start + end + 19..];
                            continue;
                        }
                        let arguments = parsed
                            .get("arguments")
                            .cloned()
                            .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
                        calls.push(ParsedToolCall { name, arguments, tool_call_id: None });
                    }
                    Err(e) => {
                        tracing::warn!("格式错误的 <tool_call_result> JSON: {e}");
                    }
                }
                remaining = &remaining[start + end + 19..];
            } else {
                break;
            }
        }

        if !remaining.trim().is_empty() {
            text_parts.push(remaining.trim().to_string());
        }

        (text_parts.join("\n"), calls)
    }

    /// 生成工具规范列表
    ///
    /// 从工具集合中提取工具规范信息。
    ///
    /// # 参数
    ///
    /// - `tools`：工具集合
    ///
    /// # 返回值
    ///
    /// 返回工具规范列表
    pub fn tool_specs(tools: &[Box<dyn Tool>]) -> Vec<ToolSpec> {
        tools.iter().map(|tool| tool.spec()).collect()
    }
}

impl ToolDispatcher for XmlToolDispatcher {
    /// 解析 XML 格式的响应
    ///
    /// 从 ChatResponse 中提取文本并解析 XML 工具调用。
    fn parse_response(&self, response: &ChatResponse) -> (String, Vec<ParsedToolCall>) {
        let text = response.text_or_empty();
        Self::parse_xml_tool_calls(text)
    }

    /// 格式化工具执行结果为 XML 格式的对话消息
    ///
    /// 将工具执行结果包装为 XML 格式的用户消息。
    fn format_results(&self, results: &[ToolExecutionResult]) -> ConversationMessage {
        let mut content = String::new();
        for result in results {
            let status = if result.success { "ok" } else { "error" };
            let _ = writeln!(
                content,
                "<tool_result name=\"{}\" status=\"{}\">\n{}\n</tool_result>",
                result.name, status, result.output
            );
        }
        ConversationMessage::Chat(ChatMessage::user(format!("[Tool results]\n{content}")))
    }

    /// 生成工具使用提示指令
    ///
    /// 生成包含工具使用协议和可用工具列表的提示文本。
    fn prompt_instructions(&self, tools: &[Box<dyn Tool>]) -> String {
        let mut instructions = String::new();
        instructions.push_str("## Tool Use Protocol\n\n");
        instructions
            .push_str("To use a tool, wrap a JSON object in <tool_call></tool_call> tags:\n\n");
        instructions.push_str(
            "```\n<tool_call>\n{\"name\": \"tool_name\", \"arguments\": {\"param\": \"value\"}}\n</tool_call>\n```\n\n",
        );
        instructions.push_str("### Available Tools\n\n");

        for tool in tools {
            let spec = tool.spec();
            let _ = writeln!(
                instructions,
                "- **{}**: {}\n  Parameters: `{}`",
                spec.id, spec.description, spec.input_schema
            );
        }

        instructions
    }

    /// 将对话历史转换为 Provider 消息格式（XML 模式）
    ///
    /// 将各种对话消息类型转换为 Provider 可理解的格式。
    fn to_provider_messages(&self, history: &[ConversationMessage]) -> Vec<ChatMessage> {
        history
            .iter()
            .flat_map(|msg| match msg {
                ConversationMessage::Chat(chat) => vec![chat.clone()],
                ConversationMessage::AssistantToolCalls { text, .. } => {
                    vec![ChatMessage::assistant(text.clone().unwrap_or_default())]
                }
                ConversationMessage::ToolResults(results) => {
                    let mut content = String::new();
                    for result in results {
                        let _ = writeln!(
                            content,
                            "<tool_result id=\"{}\">\n{}\n</tool_result>",
                            result.tool_call_id, result.content
                        );
                    }
                    vec![ChatMessage::user(format!("[Tool results]\n{content}"))]
                }
            })
            .collect()
    }

    /// XML 模式不需要发送工具规范
    ///
    /// 工具信息已嵌入提示文本中，不需要单独发送工具定义。
    fn should_send_tool_specs(&self) -> bool {
        false
    }
}

/// 原生格式工具调度器
///
/// 使用 Provider 原生的工具调用 API（如 OpenAI 的 function calling）。
/// 适用于支持原生工具调用的 Provider。
///
/// # 特点
///
/// - 直接使用 Provider 返回的工具调用结构
/// - 工具调用带有唯一 ID，支持并行调用
/// - 无需额外的提示指令
/// - 需要在请求中发送工具定义
///
/// # 示例
///
/// ```ignore
/// let dispatcher = NativeToolDispatcher;
/// let (text, calls) = dispatcher.parse_response(&response);
/// ```
pub struct NativeToolDispatcher;

impl ToolDispatcher for NativeToolDispatcher {
    /// 解析原生格式的响应
    ///
    /// 从 ChatResponse 中提取文本和原生工具调用。
    fn parse_response(&self, response: &ChatResponse) -> (String, Vec<ParsedToolCall>) {
        let text = response.text.clone().unwrap_or_default();
        let calls = response
            .tool_calls
            .iter()
            .map(|tc| ParsedToolCall {
                name: tc.name.clone(),
                arguments: serde_json::from_str(&tc.arguments).unwrap_or_else(|e| {
                    tracing::warn!(
                        tool = %tc.name,
                        error = %e,
                        "解析原生工具调用参数为 JSON 失败；使用空对象作为默认值"
                    );
                    Value::Object(serde_json::Map::new())
                }),
                tool_call_id: Some(tc.id.clone()),
            })
            .collect();
        (text, calls)
    }

    /// 格式化工具执行结果为原生格式的对话消息
    ///
    /// 将工具执行结果转换为 ToolResults 类型的消息。
    fn format_results(&self, results: &[ToolExecutionResult]) -> ConversationMessage {
        let messages = results
            .iter()
            .map(|result| ToolResultMessage {
                tool_call_id: result.tool_call_id.clone().unwrap_or_else(|| "unknown".to_string()),
                content: result.output.clone(),
            })
            .collect();
        ConversationMessage::ToolResults(messages)
    }

    /// 原生模式不需要额外的提示指令
    ///
    /// Provider 原生支持工具调用，不需要在提示中说明使用方法。
    fn prompt_instructions(&self, _tools: &[Box<dyn Tool>]) -> String {
        String::new()
    }

    /// 将对话历史转换为 Provider 消息格式（原生模式）
    ///
    /// 将各种对话消息类型转换为 Provider 原生支持的格式。
    fn to_provider_messages(&self, history: &[ConversationMessage]) -> Vec<ChatMessage> {
        history
            .iter()
            .flat_map(|msg| match msg {
                ConversationMessage::Chat(chat) => vec![chat.clone()],
                ConversationMessage::AssistantToolCalls { text, tool_calls, reasoning_content } => {
                    let mut payload = serde_json::json!({
                        "content": text,
                        "tool_calls": tool_calls,
                    });
                    if let Some(rc) = reasoning_content {
                        payload["reasoning_content"] = serde_json::json!(rc);
                    }
                    vec![ChatMessage::assistant(payload.to_string())]
                }
                ConversationMessage::ToolResults(results) => results
                    .iter()
                    .map(|result| {
                        ChatMessage::tool(
                            serde_json::json!({
                                "tool_call_id": result.tool_call_id,
                                "content": result.content,
                            })
                            .to_string(),
                        )
                    })
                    .collect(),
            })
            .collect()
    }

    /// 原生模式需要发送工具规范
    ///
    /// Provider 需要工具定义来处理工具调用。
    fn should_send_tool_specs(&self) -> bool {
        true
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
