use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub mod todo_ids;
use std::collections::BTreeMap;
use vw_api_tools::{
    PermissionRequestDto, RenderHintDto, ToolExposure, ToolIdentity, ToolResultContentDto,
    ToolResultDto, ToolSource, ToolSpecDto,
};

use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Combined UTF-8 bytes of the source, destination and result of one mutation.
pub const MAX_FILE_DELTA_BYTES: usize = 1024 * 1024;

#[derive(Clone, PartialEq, Eq)]
pub enum FileState {
    Missing,
    Text(String),
    Unknown,
}

impl FileState {
    fn bytes(&self) -> Option<usize> {
        match self {
            Self::Missing => Some(0),
            Self::Text(text) if text.len() <= MAX_FILE_DELTA_BYTES && !text.contains('\0') => {
                Some(text.len())
            }
            _ => None,
        }
    }
}

impl fmt::Debug for FileState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Missing => "Missing",
            Self::Text(_) => "Text(<redacted>)",
            Self::Unknown => "Unknown",
        })
    }
}

/// Paths are relative to the captured root and equal for non-moves.
#[derive(Clone)]
pub struct CommittedFileChange {
    pub old_path: PathBuf,
    pub new_path: PathBuf,
    pub before: FileState,
    pub after: FileState,
    /// Only set for moves, including Some(Missing) for a new destination.
    pub overwritten: Option<FileState>,
}

impl fmt::Debug for CommittedFileChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommittedFileChange").finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct CommittedFileDelta {
    pub root: PathBuf,
    pub call_id: String,
    pub sequence: u64,
    /// None marks incomplete coverage without retaining the rejected paths or snapshots.
    pub change: Option<CommittedFileChange>,
}

impl fmt::Debug for CommittedFileDelta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommittedFileDelta")
            .field("sequence", &self.sequence)
            .field("complete", &self.change.is_some())
            .finish_non_exhaustive()
    }
}

tokio::task_local! {
    static FILE_DELTA_SCOPE: FileDeltaScope;
}

/// Bind around one tool invocation. Deliver immediately so a later error or
/// cancellation cannot discard a prefix already committed by the tool.
pub struct FileDeltaScope {
    root: PathBuf,
    canonical_root: Option<PathBuf>,
    call_id: String,
    reported: AtomicBool,
    external_pending: AtomicBool,
    receive: Box<dyn Fn(CommittedFileDelta) + Send + Sync>,
}

impl FileDeltaScope {
    pub fn new(
        root: &Path,
        call_id: impl Into<String>,
        receive: impl Fn(CommittedFileDelta) + Send + Sync + 'static,
    ) -> Self {
        Self {
            root: root.to_owned(),
            canonical_root: root.canonicalize().ok().filter(|path| path.is_dir()),
            call_id: call_id.into(),
            reported: AtomicBool::new(false),
            external_pending: AtomicBool::new(false),
            receive: Box::new(receive),
        }
    }

    pub async fn scope<F: std::future::Future>(self, future: F) -> F::Output {
        FILE_DELTA_SCOPE.scope(self, future).await
    }

    pub fn sync_scope<T>(self, body: impl FnOnce() -> T) -> T {
        FILE_DELTA_SCOPE.sync_scope(self, body)
    }

    fn relative_path(&self, path: &Path) -> Option<PathBuf> {
        let root = self.canonical_root.as_ref()?;
        let relative = if path.is_absolute() {
            path.strip_prefix(root).or_else(|_| path.strip_prefix(&self.root)).ok()?
        } else {
            path
        };
        let mut resolved = root.to_path_buf();
        let mut parts = relative.components().peekable();
        while let Some(part) = parts.next() {
            let Component::Normal(name) = part else { return None };
            let lower = name.to_str()?.to_ascii_lowercase();
            if lower.contains(['\\', ':'])
                || lower.starts_with(".env")
                || lower.starts_with("id_rsa")
                || lower.starts_with("id_ed25519")
                || lower.starts_with("id_ecdsa")
                || lower.starts_with("id_dsa")
                || lower.contains("credential")
                || lower.contains("secret")
                || matches!(
                    lower.as_str(),
                    ".git" | ".ssh" | ".aws" | ".gnupg" | ".kube" | ".npmrc" | ".netrc" | ".pypirc"
                )
                || matches!(lower.rsplit('.').next(), Some("pem" | "key" | "p12" | "pfx"))
            {
                return None;
            }
            resolved.push(name);
            // Deleted or moved sources may be absent. Never follow a symlink.
            match resolved.symlink_metadata() {
                Ok(meta) if parts.peek().is_some() && meta.is_dir() => {}
                Ok(meta) if parts.peek().is_none() && meta.is_file() => {}
                Err(err)
                    if parts.peek().is_none() && err.kind() == std::io::ErrorKind::NotFound => {}
                _ => return None,
            }
        }
        let path = resolved.strip_prefix(root).ok()?;
        (!path.as_os_str().is_empty()).then(|| path.to_owned())
    }

    fn emit(&self, change: Option<CommittedFileChange>) {
        static SEQUENCE: AtomicU64 = AtomicU64::new(1);
        self.reported.store(true, Ordering::Relaxed);
        (self.receive)(CommittedFileDelta {
            root: self.canonical_root.as_ref().unwrap_or(&self.root).clone(),
            call_id: self.call_id.clone(),
            sequence: SEQUENCE.fetch_add(1, Ordering::Relaxed),
            change,
        });
    }
}

/// Report only after the mutation commits. Pass the previous destination state
/// for a move. An unknown snapshot invalidates the entire mutation.
pub fn record_committed_file_delta(
    path: &Path,
    before: FileState,
    moved_to: Option<(&Path, FileState)>,
    after: FileState,
) {
    let _ = FILE_DELTA_SCOPE.try_with(|scope| {
        let change = (|| {
            let mut bytes = before.bytes()?.checked_add(after.bytes()?)?;
            let old_path = scope.relative_path(path)?;
            let (new_path, overwritten) = match moved_to {
                Some((target, state)) => {
                    bytes = bytes.checked_add(state.bytes()?)?;
                    (scope.relative_path(target)?, Some(state))
                }
                None => (old_path.clone(), None),
            };
            (bytes <= MAX_FILE_DELTA_BYTES).then_some(CommittedFileChange {
                old_path,
                new_path,
                before,
                after,
                overwritten,
            })
        })();
        scope.emit(change);
    });
}

impl Drop for FileDeltaScope {
    fn drop(&mut self) {
        // A cancelled external call may have mutated files before returning a result.
        if self.external_pending.load(Ordering::Relaxed) {
            self.emit(None);
        }
    }
}

pub fn begin_external_file_deltas() {
    let _ = FILE_DELTA_SCOPE.try_with(|scope| scope.external_pending.store(true, Ordering::Relaxed));
}

/// Only a trusted commit callback can prove a write. Never interpret stdout or
/// agent-generated JSON as a snapshot, even for a successful process.
pub fn finish_external_file_deltas(success: bool) {
    let _ = FILE_DELTA_SCOPE.try_with(|scope| {
        scope.external_pending.store(false, Ordering::Relaxed);
        if !success || !scope.reported.load(Ordering::Relaxed) {
            scope.emit(None);
        }
    });
}

pub fn record_incomplete_file_delta() {
    let _ = FILE_DELTA_SCOPE.try_with(|scope| scope.emit(None));
}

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

pub fn find_registered_tool<'a, T: AsRef<dyn Tool>>(
    tools: &'a [T],
    requested_name: &str,
) -> Option<&'a T> {
    let matches_name = |spec: &ToolSpec, name: &str| {
        spec.id == name || spec.aliases.iter().any(|alias| alias == name)
    };
    tools
        .iter()
        .find(|tool| matches_name(&tool.as_ref().spec(), requested_name))
        .or_else(|| {
            // Some model responses qualify flat built-in tool names with "functions.".
            let name = requested_name.strip_prefix("functions.")?;
            tools.iter().find(|tool| {
                let spec = tool.as_ref().spec();
                spec.source == ToolSource::Builtin
                    && spec.identity.namespace.is_none()
                    && matches_name(&spec, name)
            })
        })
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
            | "schedule"
            | "todowrite"
            | "browser"
            | "browser_open"
    )
}

fn default_tool_concurrency_safe(tool_id: &str) -> bool {
    default_tool_read_only(tool_id)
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
