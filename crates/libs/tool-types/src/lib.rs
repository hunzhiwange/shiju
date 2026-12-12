use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub mod todo_ids;
use std::collections::BTreeMap;
use vw_api_tools::{
    PermissionRequestDto, RenderHintDto, ToolExposure, ToolIdentity, ToolResultContentDto,
    ToolResultDto, ToolSource, ToolSpecDto,
};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolResult {
    pub success: bool,
    pub output: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSpec {
    pub identity: ToolIdentity,
    pub source: ToolSource,
    pub exposure: ToolExposure,
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub input_schema: Value,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub parameters: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub destructive: bool,
    #[serde(default)]
    pub concurrency_safe: bool,
    #[serde(default)]
    pub requires_user_interaction: bool,
    #[serde(default = "default_strict_tool_schema")]
    pub strict: bool,
}

fn default_strict_tool_schema() -> bool {
    true
}

impl Default for ToolSpec {
    fn default() -> Self {
        Self {
            identity: ToolIdentity { namespace: None, name: String::new() },
            source: ToolSource::Builtin,
            exposure: ToolExposure::Direct,
            id: String::new(),
            display_name: String::new(),
            description: String::new(),
            input_schema: Value::Null,
            name: String::new(),
            parameters: Value::Null,
            aliases: Vec::new(),
            read_only: false,
            destructive: false,
            concurrency_safe: false,
            requires_user_interaction: false,
            strict: true,
        }
    }
}

impl ToolSpec {
    pub fn new(id: impl Into<String>, description: impl Into<String>, input_schema: Value) -> Self {
        let id = id.into();
        let input_schema_clone = input_schema.clone();
        Self {
            identity: ToolIdentity { namespace: None, name: id.clone() },
            name: id.clone(),
            parameters: input_schema_clone,
            display_name: id.clone(),
            description: description.into(),
            input_schema,
            id,
            ..Self::default()
        }
    }

    pub fn to_dto(&self) -> ToolSpecDto {
        ToolSpecDto {
            identity: self.identity.clone(),
            source: self.source,
            exposure: self.exposure,
            id: self.id.clone().into(),
            display_name: self.display_name.clone(),
            description: self.description.clone(),
            input_schema: self.input_schema.clone(),
            aliases: self.aliases.clone(),
            read_only: self.read_only,
            destructive: self.destructive,
            concurrency_safe: self.concurrency_safe,
            requires_user_interaction: self.requires_user_interaction,
            strict: self.strict,
        }
    }

    pub fn with_display_name(mut self, display_name: impl Into<String>) -> Self {
        self.display_name = display_name.into();
        self
    }

    pub fn with_aliases<I, S>(mut self, aliases: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.aliases = aliases.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn with_destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }

    pub fn with_concurrency_safe(mut self, concurrency_safe: bool) -> Self {
        self.concurrency_safe = concurrency_safe;
        self
    }

    pub fn with_requires_user_interaction(mut self, requires_user_interaction: bool) -> Self {
        self.requires_user_interaction = requires_user_interaction;
        self
    }

    pub fn with_strict(mut self, strict: bool) -> Self {
        self.strict = strict;
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolContextUpdate {
    pub key: String,
    #[serde(default)]
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolExtraMessage {
    pub role: String,
    #[serde(default)]
    pub content: Value,
}

impl ToolExtraMessage {
    pub fn meta_user_text(content: impl Into<String>) -> Self {
        Self { role: "user".to_string(), content: Value::String(content.into()) }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolRenderHint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub metadata: Value,
}

impl ToolRenderHint {
    pub fn titled(title: impl Into<String>) -> Self {
        Self {
            title: Some(title.into()),
            metadata: Value::Object(Default::default()),
            ..Self::default()
        }
    }

    pub fn to_dto(&self) -> RenderHintDto {
        RenderHintDto {
            title: self.title.clone(),
            kind: self.kind.clone(),
            summary: self.summary.clone(),
            metadata: self.metadata.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolCallTelemetry {
    #[serde(default)]
    pub success: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolCallResult {
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub model_result: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub content_blocks: Vec<ToolResultContentDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_hint: Option<ToolRenderHint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_request: Option<PermissionRequestDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context_updates: Vec<ToolContextUpdate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_messages: Vec<ToolExtraMessage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry: Option<ToolCallTelemetry>,
}

impl ToolCallResult {
    pub fn from_legacy_result(result: ToolResult) -> Self {
        let success = result.success;
        let output = result.output;
        let error = result.error;
        let model_text =
            if success { output.clone() } else { error.clone().unwrap_or_else(|| output.clone()) };

        Self {
            data: json!({
                "success": success,
                "output": output,
                "error": error,
            }),
            model_result: Value::String(model_text),
            telemetry: Some(ToolCallTelemetry { success, ..ToolCallTelemetry::default() }),
            ..Self::default()
        }
    }

    pub fn to_dto(&self) -> ToolResultDto {
        self.to_dto_with_meta(None, None)
    }

    pub fn to_dto_with_meta(
        &self,
        tool_id: Option<&str>,
        tool_use_id: Option<&str>,
    ) -> ToolResultDto {
        let model_result = self.default_model_result();
        let mut content = self.content_blocks.clone();

        if content.is_empty() {
            match &model_result {
                Value::String(text) if !text.trim().is_empty() => {
                    content.push(ToolResultContentDto::Text { text: text.clone() });
                }
                Value::Null => {}
                other => content.push(ToolResultContentDto::Json { value: other.clone() }),
            }
        }

        if content.is_empty() && !self.data.is_null() {
            content.push(ToolResultContentDto::Json { value: self.data.clone() });
        }

        ToolResultDto {
            tool_use_id: tool_use_id.map(ToOwned::to_owned),
            tool_id: tool_id.map(|id| id.to_string().into()),
            success: Some(self.is_success()),
            content,
            data: self.data.clone(),
            model_result,
            render_hint: self.render_hint.as_ref().map(ToolRenderHint::to_dto),
            permission_request: self.permission_request.clone(),
            context_updates: self
                .context_updates
                .iter()
                .filter_map(|update| serde_json::to_value(update).ok())
                .collect(),
            extra_messages: self
                .extra_messages
                .iter()
                .filter_map(|message| serde_json::to_value(message).ok())
                .collect(),
            telemetry: self
                .telemetry
                .as_ref()
                .and_then(|telemetry| serde_json::to_value(telemetry).ok()),
        }
    }

    pub fn is_success(&self) -> bool {
        self.telemetry
            .as_ref()
            .map(|telemetry| telemetry.success)
            .or_else(|| self.data.get("success").and_then(Value::as_bool))
            .unwrap_or_else(|| {
                !self.data.get("error").is_some_and(|error| {
                    if error.is_null() {
                        return false;
                    }
                    if let Some(text) = error.as_str() {
                        return !text.trim().is_empty();
                    }
                    true
                })
            })
    }

    pub fn default_model_result(&self) -> Value {
        if !self.model_result.is_null() {
            return self.model_result.clone();
        }

        if let Some(output) = self.data.get("output") {
            return output.clone();
        }

        if let Some(error) = self.data.get("error") {
            return error.clone();
        }

        if !self.data.is_null() {
            return self.data.clone();
        }

        Value::String(String::new())
    }

    pub fn model_text(&self) -> String {
        match self.default_model_result() {
            Value::String(text) => text,
            Value::Null => String::new(),
            other => serde_json::to_string_pretty(&other).unwrap_or_else(|_| other.to_string()),
        }
    }

    pub fn error_text(&self) -> Option<String> {
        if let Some(error) = self.data.get("error").and_then(Value::as_str) {
            return Some(error.to_string());
        }

        if self.is_success() {
            return None;
        }

        let text = self.model_text();
        (!text.trim().is_empty()).then_some(text)
    }

    pub fn render_title(&self, fallback: &str) -> String {
        self.render_hint
            .as_ref()
            .and_then(|hint| hint.title.clone())
            .unwrap_or_else(|| fallback.to_string())
    }

    pub fn render_metadata(&self) -> Value {
        self.render_hint
            .as_ref()
            .map(|hint| {
                if hint.metadata.is_null() {
                    Value::Object(Default::default())
                } else {
                    hint.metadata.clone()
                }
            })
            .unwrap_or_else(|| Value::Object(Default::default()))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub trait ToolBounds: Send + Sync {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + Sync> ToolBounds for T {}

#[cfg(target_arch = "wasm32")]
pub trait ToolBounds {}
#[cfg(target_arch = "wasm32")]
impl<T> ToolBounds for T {}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait Tool: ToolBounds {
    fn name(&self) -> &str;

    fn description(&self) -> &str;

    fn parameters_schema(&self) -> Value;

    async fn execute(&self, args: Value) -> anyhow::Result<ToolResult>;

    fn validate_input(&self, input: Value) -> anyhow::Result<Value> {
        Ok(input)
    }

    async fn check_permissions(&self, _input: &Value) -> anyhow::Result<()> {
        Ok(())
    }

    async fn call(&self, input: Value) -> anyhow::Result<ToolCallResult> {
        let legacy = self.execute(input).await?;
        let mut result = ToolCallResult::from_legacy_result(legacy);
        result.model_result = self.map_result_for_model(&result);
        if result.render_hint.is_none() {
            result.render_hint = self.render_hint(&result);
        }
        Ok(result)
    }

    fn map_result_for_model(&self, result: &ToolCallResult) -> Value {
        result.default_model_result()
    }

    fn render_hint(&self, result: &ToolCallResult) -> Option<ToolRenderHint> {
        result
            .render_hint
            .clone()
            .or_else(|| Some(ToolRenderHint::titled(self.spec().display_name.clone())))
    }

    fn is_concurrency_safe(&self) -> bool {
        default_tool_concurrency_safe(self.name())
    }

    fn is_read_only(&self) -> bool {
        default_tool_read_only(self.name())
    }

    fn to_audit_input(&self, input: &Value) -> Value {
        input.clone()
    }

    fn spec(&self) -> ToolSpec {
        let tool_name = self.name();
        ToolSpec::new(tool_name, self.description(), self.parameters_schema())
            .with_display_name(tool_name)
            .with_aliases(default_tool_aliases(tool_name))
            .with_read_only(self.is_read_only())
            .with_destructive(default_tool_destructive(tool_name))
            .with_concurrency_safe(self.is_concurrency_safe())
            .with_requires_user_interaction(default_tool_requires_user_interaction(tool_name))
            .with_strict(true)
    }
}

fn default_tool_aliases(tool_id: &str) -> Vec<String> {
    match tool_id {
        "shell" => vec!["bash".to_string()],
        "edit" => vec!["file_edit".to_string()],
        "file_read" => vec!["read".to_string()],
        "file_write" => vec!["write".to_string()],
        "web_fetch" => vec!["webfetch".to_string()],
        "web_search_tool" => vec!["websearch".to_string()],
        _ => Vec::new(),
    }
}

fn default_tool_read_only(tool_id: &str) -> bool {
    matches!(
        tool_id,
        "file_read"
            | "glob"
            | "glob_search"
            | "content_search"
            | "grep"
            | "codesearch"
            | "memory_recall"
            | "cron_list"
            | "cron_preview"
            | "cron_runs"
            | "pdf_read"
            | "image_asset_read"
            | "web_fetch"
            | "web_search_tool"
    )
}

fn default_tool_destructive(tool_id: &str) -> bool {
    matches!(
        tool_id,
        "edit"
            | "file_write"
            | "apply_patch"
            | "shell"
            | "process"
            | "cron_add"
            | "cron_remove"
            | "cron_update"
            | "cron_run"
            | "memory_store"
            | "memory_forget"
            | "schedule"
            | "todowrite"
            | "browser"
            | "browser_open"
    )
}

fn default_tool_concurrency_safe(tool_id: &str) -> bool {
    default_tool_read_only(tool_id) || matches!(tool_id, "memory_recall")
}

fn default_tool_requires_user_interaction(tool_id: &str) -> bool {
    matches!(tool_id, "question")
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
mod dynamic_tools_tests;
