use crate::session_tool::SessionTool;
use crate::ports::{SessionHost, SessionStreamExecutor};
use tool_types::{Tool, ToolResult};
use session_port::{SessionScope, SessionSnapshot};
use std::sync::Arc;

#[async_trait::async_trait]
pub trait ThreadHost: SessionHost {
    async fn fork(scope: SessionScope, parent: &str, source: &str, message: Option<&str>) -> anyhow::Result<session_info::Info>;
    fn pinned(tenant: &TenantScope, project: &str) -> anyhow::Result<std::collections::HashSet<String>>;
    fn pin(tenant: &TenantScope, project: &str, thread: &str, pinned: bool) -> anyhow::Result<bool>;
    async fn title(directory: PathBuf, tenant: TenantScope, id: String, title: String) -> anyhow::Result<session_info::Info>;
    async fn archive(directory: PathBuf, tenant: TenantScope, id: String, archived: bool) -> anyhow::Result<session_info::Info>;
}

use async_trait::async_trait;
use serde_json::{Value, json};
use std::path::PathBuf;
use vw_api_transport::id::TenantScope;

pub struct CreateThreadTool<H: ThreadHost> {
    parent_id: Option<String>,
    directory: PathBuf,
    session_tool: SessionTool<H>,
}

impl<H: ThreadHost> CreateThreadTool<H> {
    pub fn new(parent_id: Option<String>, directory: PathBuf) -> Self {
        let session_tool = SessionTool::new(parent_id.clone(), directory.clone());
        Self { parent_id, directory, session_tool }
    }

    #[doc(hidden)]
    pub fn with_coordinator(
        mut self,
        coordinator: impl Into<H::Coordinator>,
    ) -> Self {
        self.session_tool = self.session_tool.with_coordinator(coordinator);
        self
    }

    #[doc(hidden)]
    pub fn with_stream_executor(mut self, executor: SessionStreamExecutor<H::Error>) -> Self {
        self.session_tool = self.session_tool.with_stream_executor(executor);
        self
    }
}

#[async_trait]
impl<H: ThreadHost> Tool for CreateThreadTool<H> {
    fn name(&self) -> &str {
        "create_thread"
    }

    fn description(&self) -> &str {
        "Create a visible thread in the current project."
    }

    fn parameters_schema(&self) -> Value {
        json!({"type":"object","properties":{
            "prompt":{"type":"string","minLength":1},
            "title":{"type":"string","minLength":1}
        },"required":["prompt"],"additionalProperties":false})
    }

    async fn execute(&self, args: Value) -> anyhow::Result<ToolResult> {
        let object = args
            .as_object()
            .ok_or_else(|| anyhow::anyhow!("create_thread arguments must be an object"))?;
        if let Some(field) = object.keys().find(|key| !["prompt", "title"].contains(&key.as_str()))
        {
            anyhow::bail!("unsupported create_thread field '{field}'");
        }
        let prompt = object
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow::anyhow!("'prompt' must be a non-empty string"))?;
        let title = match object.get("title") {
            Some(value) => value
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow::anyhow!("'title' must be a non-empty string"))?,
            None => "Task",
        };
        let parent_id = self
            .parent_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| anyhow::anyhow!("create_thread requires a current thread ID"))?;
        let scope = SessionScope::new(SessionTool::<H>::tenant_scope(), &self.directory)?;
        let parent = H::load(scope, parent_id).await?;
        let created = self
            .session_tool
            .execute(json!({"action":"create","title":title,"prompt":prompt}))
            .await?;
        let created_data: Value = serde_json::from_str(&created.output)?;
        Ok(ToolResult {
            success: created.success,
            output: serde_json::to_string(&json!({
                "thread_id": created_data["session_id"],
                "project_id": parent.info.project_id,
                "directory": created_data["directory"],
                "title": title,
                "state": created_data["state"]
            }))?,
            error: created.error,
        })
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }
}

pub struct SendMessageToThreadTool<H: ThreadHost> {
    parent_id: Option<String>,
    directory: PathBuf,
    session_tool: SessionTool<H>,
}

impl<H: ThreadHost> SendMessageToThreadTool<H> {
    pub fn new(parent_id: Option<String>, directory: PathBuf) -> Self {
        let session_tool = SessionTool::new(parent_id.clone(), directory.clone());
        Self { parent_id, directory, session_tool }
    }

    #[doc(hidden)]
    pub fn with_coordinator(
        mut self,
        coordinator: impl Into<H::Coordinator>,
    ) -> Self {
        self.session_tool = self.session_tool.with_coordinator(coordinator);
        self
    }

    #[doc(hidden)]
    pub fn with_stream_executor(mut self, executor: SessionStreamExecutor<H::Error>) -> Self {
        self.session_tool = self.session_tool.with_stream_executor(executor);
        self
    }
}

#[async_trait]
impl<H: ThreadHost> Tool for SendMessageToThreadTool<H> {
    fn name(&self) -> &str {
        "send_message_to_thread"
    }
    fn description(&self) -> &str {
        "Send a message to an idle visible child thread."
    }
    fn parameters_schema(&self) -> Value {
        json!({"type":"object","properties":{"thread_id":{"type":"string","minLength":1},"prompt":{"type":"string","minLength":1}},"required":["thread_id","prompt"],"additionalProperties":false})
    }
    async fn execute(&self, args: Value) -> anyhow::Result<ToolResult> {
        let object = query_args(&args, &["thread_id", "prompt"])?;
        let id = object
            .get("thread_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| anyhow::anyhow!("thread_id must be a non-empty string"))?;
        let prompt = object
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|prompt| !prompt.is_empty())
            .ok_or_else(|| anyhow::anyhow!("prompt must be a non-empty string"))?;
        query_child::<H>(&self.parent_id, &self.directory, id).await?;
        let result = self
            .session_tool
            .execute(json!({"action":"send","session_id":id,"prompt":prompt}))
            .await?;
        let output: Value = serde_json::from_str(&result.output)?;
        Ok(ToolResult {
            success: result.success,
            output: json!({"thread_id":id,"state":output["state"]}).to_string(),
            error: result.error,
        })
    }
    fn is_concurrency_safe(&self) -> bool {
        true
    }
}

macro_rules! query_tool {
    ($name:ident<$host:ident>, $tool_name:literal, $description:literal, $schema:expr, $body:expr) => {
        pub struct $name<$host: ThreadHost> {
            host: std::marker::PhantomData<Arc<$host>>,
            parent_id: Option<String>,
            directory: PathBuf,
        }
        impl<$host: ThreadHost> Clone for $name<$host> {
            fn clone(&self) -> Self {
                Self::new(self.parent_id.clone(), self.directory.clone())
            }
        }
        impl<$host: ThreadHost> $name<$host> {
            pub fn new(parent_id: Option<String>, directory: PathBuf) -> Self {
                Self { parent_id, directory, host: std::marker::PhantomData }
            }
        }
        #[async_trait]
        impl<$host: ThreadHost> Tool for $name<$host> {
            fn name(&self) -> &str {
                $tool_name
            }
            fn description(&self) -> &str {
                $description
            }
            fn parameters_schema(&self) -> Value {
                $schema
            }
            async fn execute(&self, args: Value) -> anyhow::Result<ToolResult> {
                ($body)(self.clone(), args).await
            }
            fn is_concurrency_safe(&self) -> bool {
                true
            }
        }
    };
}

fn query_args<'a>(
    args: &'a Value,
    allowed: &[&str],
) -> anyhow::Result<&'a serde_json::Map<String, Value>> {
    let object =
        args.as_object().ok_or_else(|| anyhow::anyhow!("thread arguments must be an object"))?;
    if let Some(field) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        anyhow::bail!("unsupported thread query field '{field}'");
    }
    Ok(object)
}

async fn query_parent<H: ThreadHost>(
    parent_id: &Option<String>,
    directory: &PathBuf,
) -> anyhow::Result<(String, SessionScope, String)> {
    let id = parent_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("current thread ID required"))?;
    let scope = SessionScope::new(SessionTool::<H>::tenant_scope(), directory)?;
    let parent = H::load(scope.clone(), id).await?;
    Ok((id.to_string(), scope, parent.info.project_id))
}

async fn query_child<H: ThreadHost>(
    parent_id: &Option<String>,
    directory: &PathBuf,
    id: &str,
) -> anyhow::Result<SessionSnapshot> {
    let (parent, scope, project_id) = query_parent::<H>(parent_id, directory).await?;
    load_visible_child::<H>(&parent, &scope, &project_id, id).await
}

async fn load_visible_child<H: ThreadHost>(
    parent: &str,
    scope: &SessionScope,
    project_id: &str,
    id: &str,
) -> anyhow::Result<SessionSnapshot> {
    let child = H::load(scope.clone(), id).await?;
    if child.info.parent_id.as_deref() != Some(parent)
        || child.info.project_id != project_id
        || !child.info.is_visible_task()
    {
        anyhow::bail!("thread is not a visible child of the current thread");
    }
    Ok(child)
}

fn run_sync<T: Send>(operation: impl FnOnce() -> anyhow::Result<T> + Send) -> anyhow::Result<T> {
    std::thread::scope(|scope| {
        scope.spawn(operation).join().map_err(|panic| {
            let message = panic
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("unknown panic");
            anyhow::anyhow!("thread metadata operation panicked: {message}")
        })?
    })
}

query_tool!(
    ForkThreadTool<H>,
    "fork_thread",
    "Fork a visible child thread in the current project.",
    json!({"type":"object","properties":{"thread_id":{"type":"string","minLength":1},"message_id":{"type":"string","minLength":1}},"required":["thread_id"],"additionalProperties":false}),
    |tool: ForkThreadTool<H>, args: Value| async move {
        let object = query_args(&args, &["thread_id", "message_id"])?;
        let id = object
            .get("thread_id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| anyhow::anyhow!("thread_id required"))?;
        let message_id = match object.get("message_id") {
            Some(value) => Some(
                value
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or_else(|| anyhow::anyhow!("message_id must be a non-empty string"))?,
            ),
            None => None,
        };
        let (parent, scope, _) = query_parent::<H>(&tool.parent_id, &tool.directory).await?;
        let created = H::fork(scope, &parent, id, message_id).await?;
        Ok(ToolResult { success: true, output: json!({"thread_id":created.id,"project_id":created.project_id,"parent_thread_id":parent}).to_string(), error: None })
    }
);

query_tool!(
    ListThreadsTool<H>,
    "list_threads",
    "List visible threads in the current project and parent thread.",
    json!({"type":"object","properties":{},"additionalProperties":false}),
    |tool: ListThreadsTool<H>, args: Value| async move {
        query_args(&args, &[])?;
        let (parent, scope, project_id) = query_parent::<H>(&tool.parent_id, &tool.directory).await?;
        let pinned_project_id = project_id.clone();
        let tenant = scope.tenant().clone();
        let pinned = run_sync(move || H::pinned(&tenant, &pinned_project_id))?;
        let threads = H::visible(scope, &parent)
            .await?
            .into_iter()
            .filter(|info| info.time.archived.is_none())
            .map(|info| {
                json!({
                    "thread_id": info.id, "project_id": project_id, "title": info.title,
                    "parent_thread_id": parent, "updated_ms": info.time.updated,
                    "pinned": pinned.contains(&info.id)
                })
            })
            .collect::<Vec<_>>();
        Ok(ToolResult {
            success: true,
            output: json!({"threads":threads}).to_string(),
            error: None,
        })
    }
);

query_tool!(
    SetThreadPinnedTool<H>,
    "set_thread_pinned",
    "Pin or unpin a visible child thread in the current project.",
    json!({"type":"object","properties":{"thread_id":{"type":"string","minLength":1},"pinned":{"type":"boolean"}},"required":["thread_id","pinned"],"additionalProperties":false}),
    |tool: SetThreadPinnedTool<H>, args: Value| async move {
        let object = query_args(&args, &["thread_id", "pinned"])?;
        let id = object
            .get("thread_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| anyhow::anyhow!("thread_id must be a non-empty string"))?;
        let pinned = object
            .get("pinned")
            .and_then(Value::as_bool)
            .ok_or_else(|| anyhow::anyhow!("pinned must be a boolean"))?;
        let child = query_child::<H>(&tool.parent_id, &tool.directory, id).await?;
        let project_id = child.info.project_id.clone();
        let thread_id = id.to_string();
        let tenant = SessionTool::<H>::tenant_scope();
        let actual = run_sync({
            let project_id = project_id.clone();
            let thread_id = thread_id.clone();
            move || {
                H::pin(
                    &tenant,
                    &project_id,
                    &thread_id,
                    pinned,
                )
            }
        })?;
        Ok(ToolResult {
            success: true,
            output: json!({"thread_id":thread_id,"project_id":project_id,"pinned":actual})
                .to_string(),
            error: None,
        })
    }
);

query_tool!(
    ReadThreadTool<H>,
    "read_thread",
    "Read a visible child thread.",
    json!({"type":"object","properties":{"thread_id":{"type":"string"},"max_chars":{"type":"integer","minimum":1}},"required":["thread_id"],"additionalProperties":false}),
    |tool: ReadThreadTool<H>, args: Value| async move {
        let object = query_args(&args, &["thread_id", "max_chars"])?;
        let id = object
            .get("thread_id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| anyhow::anyhow!("thread_id required"))?;
        query_child::<H>(&tool.parent_id, &tool.directory, id).await?;
        let mut legacy = json!({"action":"read","session_id":id});
        if let Some(max_chars) = object.get("max_chars") {
            legacy["max_chars"] = max_chars.clone();
        }
        let result = SessionTool::<H>::new(tool.parent_id.clone(), tool.directory.clone())
            .execute(legacy)
            .await?;
        let mut output: Value = serde_json::from_str(&result.output)?;
        output.as_object_mut().expect("read result object").remove("session_id");
        output["thread_id"] = json!(id);
        Ok(ToolResult { success: true, output: output.to_string(), error: None })
    }
);

query_tool!(
    SetThreadTitleTool<H>,
    "set_thread_title",
    "Update the title of a visible child thread.",
    json!({"type":"object","properties":{"thread_id":{"type":"string","minLength":1},"title":{"type":"string","minLength":1}},"required":["thread_id","title"],"additionalProperties":false}),
    |tool: SetThreadTitleTool<H>, args: Value| async move {
        let object = query_args(&args, &["thread_id", "title"])?;
        let id = object
            .get("thread_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| anyhow::anyhow!("thread_id must be a non-empty string"))?;
        let title = object
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .ok_or_else(|| anyhow::anyhow!("title must be a non-empty string"))?;
        query_child::<H>(&tool.parent_id, &tool.directory, id).await?;
        let tenant = SessionTool::<H>::tenant_scope();
        let directory = tool.directory.clone();
        let id = id.to_string();
        let title = title.to_string();
        let updated = H::title(directory, tenant, id, title).await?;
        Ok(ToolResult { success: true, output: json!({"thread_id":updated.id,"project_id":updated.project_id,"title":updated.title}).to_string(), error: None })
    }
);

query_tool!(
    SetThreadArchivedTool<H>,
    "set_thread_archived",
    "Archive or restore a visible child thread.",
    json!({"type":"object","properties":{"thread_id":{"type":"string","minLength":1},"archived":{"type":"boolean"}},"required":["thread_id","archived"],"additionalProperties":false}),
    |tool: SetThreadArchivedTool<H>, args: Value| async move {
        let object = query_args(&args, &["thread_id", "archived"])?;
        let id = object
            .get("thread_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| anyhow::anyhow!("thread_id must be a non-empty string"))?;
        let archived = object
            .get("archived")
            .and_then(Value::as_bool)
            .ok_or_else(|| anyhow::anyhow!("archived must be a boolean"))?;
        query_child::<H>(&tool.parent_id, &tool.directory, id).await?;
        let tenant = SessionTool::<H>::tenant_scope();
        let directory = tool.directory.clone();
        let id = id.to_string();
        let updated = H::archive(directory, tenant, id, archived).await?;
        Ok(ToolResult { success: true, output: json!({"thread_id":updated.id,"project_id":updated.project_id,"archived":updated.time.archived.is_some()}).to_string(), error: None })
    }
);

query_tool!(
    WaitThreadsTool<H>,
    "wait_threads",
    "Wait for visible child threads.",
    json!({"type":"object","properties":{"thread_ids":{"type":"array","items":{"type":"string"},"minItems":1},"timeout_ms":{"type":"integer","minimum":0}},"required":["thread_ids"],"additionalProperties":false}),
    |tool: WaitThreadsTool<H>, args: Value| async move {
        let object = query_args(&args, &["thread_ids", "timeout_ms"])?;
        let ids = object
            .get("thread_ids")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow::anyhow!("thread_ids required"))?;
        if ids.is_empty() {
            anyhow::bail!("thread_ids must not be empty");
        }
        let (parent, scope, project) = query_parent::<H>(&tool.parent_id, &tool.directory).await?;
        for id in ids {
            let id = id
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or_else(|| anyhow::anyhow!("thread_ids must contain strings"))?;
            load_visible_child::<H>(&parent, &scope, &project, id).await?;
        }
        let mut legacy = json!({"action":"wait","session_ids":ids});
        if let Some(timeout_ms) = object.get("timeout_ms") {
            legacy["timeout_ms"] = timeout_ms.clone();
        }
        let result = SessionTool::<H>::new(tool.parent_id.clone(), tool.directory.clone())
            .execute(legacy)
            .await?;
        let mut output: Value = serde_json::from_str(&result.output)?;
        if let Some(tasks) = output["tasks"].as_array_mut() {
            for task in tasks {
                if let Some(id) =
                    task.as_object_mut().and_then(|task| task.remove("task_session_id"))
                {
                    // A wait may finish after the initial visibility check. Read only the
                    // committed final reply, never reasoning, tool payloads or earlier turns.
                    if task["state"] == "succeeded"
                        && let Some(child_id) = id.as_str()
                        && let Ok(child) =
                            load_visible_child::<H>(&parent, &scope, &project, child_id).await
                        && let Some(summary) = final_reply_preview(&child)
                    {
                        task["summary"] = json!(summary);
                    }
                    task["thread_id"] = id;
                }
            }
        }
        Ok(ToolResult { success: true, output: output.to_string(), error: None })
    }
);

fn final_reply_preview(child: &SessionSnapshot) -> Option<String> {
    use message_types::{Info, Part};
    let reply = child.history.last()?;
    if !matches!(&reply.info, Info::Assistant(_)) {
        return None;
    }
    reply.parts.iter().rev().find_map(|part| {
        let Part::Text(text) = part else { return None };
        let body = text.text.trim();
        (text.synthetic != Some(true) && text.ignored != Some(true) && !body.is_empty())
            .then(|| body.chars().take(160).collect())
    })
}

#[cfg(test)]
mod value_tests;
