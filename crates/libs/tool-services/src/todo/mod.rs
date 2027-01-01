mod normalize;
mod schema;
mod store;

#[cfg(test)]
#[path = "normalize_tests.rs"]
mod normalize_tests;
#[cfg(test)]
#[path = "schema_tests.rs"]
mod schema_tests;
#[cfg(test)]
#[path = "store_tests.rs"]
mod store_tests;
#[cfg(test)]
mod tests;

use tool_types::{
    Tool, ToolCallResult, ToolCallTelemetry, ToolRenderHint, ToolResult, ToolSpec,
};
use async_trait::async_trait;
use serde_json::{Value, json};
use vw_api_tools::ToolResultContentDto;

pub use todo_types::{LegacyTodo, Todo};
pub use self::store::read_session_todos_scoped;

use self::store::{read_for_ui, write_todos, write_todos_scoped};

pub fn read_session_todos(session: &str) -> Vec<Todo> {
    read_for_ui(session)
}

pub fn write_session_todos(session: &str, todos: Vec<Todo>) -> anyhow::Result<String> {
    write_todos(session, json!({ "todos": todos, "merge": false }))
}

#[cfg(test)]
pub fn write_session_todos_for_test(
    session: &str,
    todos: Vec<Todo>,
) -> anyhow::Result<String> {
    write_session_todos(session, todos)
}

pub fn read_for_session(session: &str) -> anyhow::Result<String> {
    Ok(serde_json::to_string_pretty(&read_for_ui(session))?)
}

pub fn write_for_session(input: &str, session: &str) -> anyhow::Result<String> {
    let raw = input.trim();
    if raw.is_empty() { anyhow::bail!("缺少参数"); }
    let args: serde_json::Value = serde_json::from_str(raw)?;
    write_todos(session, args)
}

#[derive(Clone)]
pub struct TodoReadTool {
    session: String,
    scope: Option<String>,
}

impl TodoReadTool {
    pub fn new(session: String) -> Self {
        Self { session, scope: None }
    }

    pub fn new_scoped(session: String, scope: Option<String>) -> Self {
        Self { session, scope }
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for TodoReadTool {
    fn name(&self) -> &str {
        "todoread"
    }

    fn description(&self) -> &str {
        include_str!("todoread.txt")
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {}
        })
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new(
            "TodoRead",
            self.description(),
            self.parameters_schema(),
        )
        .with_display_name("TodoRead")
        .with_aliases(vec!["todoread".to_string()])
        .with_read_only(true)
        .with_destructive(false)
        .with_concurrency_safe(true)
        .with_requires_user_interaction(false)
        .with_strict(true)
    }

    async fn call(&self, _input: Value) -> anyhow::Result<ToolCallResult> {
        let todos = read_session_todos_scoped(&self.session, self.scope.as_deref());
        let todo_count = todos.len();
        let output = serde_json::to_string_pretty(&todos)?;
        let data = json!({ "todos": todos });

        Ok(ToolCallResult {
            data: data.clone(),
            model_result: Value::String(output),
            content_blocks: vec![ToolResultContentDto::Json { value: data }],
            render_hint: Some(ToolRenderHint {
                title: Some("TodoRead".to_string()),
                kind: Some("todo_read".to_string()),
                summary: Some(format!("Read {} todo(s)", todo_count)),
                metadata: json!({ "count": todo_count }),
            }),
            telemetry: Some(ToolCallTelemetry { success: true, ..ToolCallTelemetry::default() }),
            ..ToolCallResult::default()
        })
    }

    async fn execute(&self, _args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let normalized = read_session_todos_scoped(&self.session, self.scope.as_deref());
        let output = serde_json::to_string_pretty(&normalized)?;
        Ok(ToolResult { success: true, output, error: None })
    }
}

#[derive(Clone)]
pub struct TodoWriteTool {
    session: String,
    scope: Option<String>,
}

impl TodoWriteTool {
    pub fn new(session: String) -> Self {
        Self::new_scoped(session, None)
    }

    pub fn new_scoped(session: String, scope: Option<String>) -> Self {
        Self { session, scope }
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for TodoWriteTool {
    fn name(&self) -> &str {
        "todowrite"
    }

    fn description(&self) -> &str {
        include_str!("todowrite.txt")
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "todos": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "id": {
                                "type": ["string", "number"]
                            },
                            "content": {
                                "type": "string"
                            },
                            "status": {
                                "type": "string",
                                "enum": schema::TODO_STATUSES
                            },
                            "priority": {
                                "type": "string"
                            }
                        }
                    }
                },
                "merge": {
                    "type": "boolean"
                }
            },
            "required": ["todos"]
        })
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new(
            "TodoWrite",
            self.description(),
            self.parameters_schema(),
        )
        .with_display_name("TodoWrite")
        .with_aliases(vec!["todowrite".to_string()])
        .with_read_only(false)
        .with_destructive(false)
        .with_concurrency_safe(false)
        .with_requires_user_interaction(false)
        .with_strict(true)
    }

    async fn call(&self, input: Value) -> anyhow::Result<ToolCallResult> {
        let args: schema::WriteArgs = serde_json::from_value(input)?;
        let merge = args.merge;
        let (previous, next) = write_todos_scoped(&self.session, args, self.scope.as_deref())?;
        let output = serde_json::to_string_pretty(&next)?;
        let next_count = next.len();
        let data = json!({
            "oldTodos": previous,
            "newTodos": next,
            "merge": merge,
        });

        Ok(ToolCallResult {
            data: data.clone(),
            model_result: Value::String(output),
            content_blocks: vec![ToolResultContentDto::Json { value: data }],
            render_hint: Some(ToolRenderHint {
                title: Some("TodoWrite".to_string()),
                kind: Some("todo_write".to_string()),
                summary: Some(format!("Updated {} todo(s)", next_count)),
                metadata: json!({
                    "count": next_count,
                    "merge": merge,
                }),
            }),
            telemetry: Some(ToolCallTelemetry { success: true, ..ToolCallTelemetry::default() }),
            ..ToolCallResult::default()
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let args = serde_json::from_value(args)?;
        let (_, next) = write_todos_scoped(&self.session, args, self.scope.as_deref())?;
        let output = serde_json::to_string_pretty(&next)?;

        Ok(ToolResult { success: true, output, error: None })
    }
}
