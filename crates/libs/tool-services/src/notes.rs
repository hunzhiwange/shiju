use agent_database::GlobalDatabase;
use agent_knowledge::store::content_hash;
use app_settings_store::settings_store::GatewaySettingsStore;
use async_trait::async_trait;
use config_tools::{MEMO_CREATE_TOOL_ID, STICKY_CREATE_TOOL_ID};
use gateway_desktop_settings::note_record::{
    CreateNoteError, MEMOS_NAMESPACE, STICKIES_NAMESPACE, create_sticky_in_raw,
    create_text_memo_in_raw,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};
use tool_context::{context::current_tool_use_context, host::ContextHost};
use tool_types::{Tool, ToolResult};
use vw_api_transport::TenantScope;

#[cfg(test)]
#[path = "notes_tests.rs"]
mod tests;

const INVALID_MEMO: &str = "Provide non-empty memo text within size limits.";
const INVALID_STICKY: &str = "Provide non-empty sticky note text within size limits.";
const DENIED: &str = "Note creation not authorized.";
const FAILED: &str = "Failed to save note.";
const UNKNOWN: &str = "Note write outcome uncertain. Check existing notes before retrying.";
const MAX_TITLE_BYTES: usize = 512;
const MAX_TEXT_BYTES: usize = 512 * 1024;
type ResultOf<T> = Result<T, &'static str>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteCreateKind {
    Memo,
    Sticky,
}

impl NoteCreateKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Memo => MEMO_CREATE_TOOL_ID,
            Self::Sticky => STICKY_CREATE_TOOL_ID,
        }
    }

    fn invalid_message(self) -> &'static str {
        match self {
            Self::Memo => INVALID_MEMO,
            Self::Sticky => INVALID_STICKY,
        }
    }
}

#[derive(Clone)]
pub struct NoteCreateTool {
    kind: NoteCreateKind,
    resolve: Arc<dyn Fn() -> ResultOf<Scope> + Send + Sync>,
}

#[derive(Clone)]
struct Scope {
    store: GatewaySettingsStore,
    tenant: TenantScope,
    receipt: PathBuf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemoArgs {
    title: Option<String>,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StickyArgs {
    text: String,
}

fn turn_receipts(home: &Path, tenant: &TenantScope, session: &str, turn: &str) -> PathBuf {
    let key = content_hash(
        &json!([tenant.platform_id(), tenant.company_id(), tenant.user_id(), session, turn])
            .to_string(),
    );
    home.join("note-write-receipts").join(key)
}

impl NoteCreateTool {
    pub fn new<H: ContextHost>(kind: NoteCreateKind) -> Self {
        Self {
            kind,
            resolve: Arc::new(move || {
                let ctx = current_tool_use_context::<H>().ok_or(DENIED)?;
                ctx.knowledge_dataset_ids().ok_or(DENIED)?;
                if ctx.is_delegated()
                    || ctx.is_task_reply()
                    || !H::can_act(ctx.security().ok_or(DENIED)?)
                {
                    return Err(DENIED);
                }
                let tenant = ctx.tenant_scope();
                let call = ctx.tool_call_id().filter(|s| !s.trim().is_empty()).ok_or(DENIED)?;
                let turn = ctx.turn_id().filter(|s| !s.trim().is_empty()).ok_or(DENIED)?;
                let home = &agent_paths::paths().home;
                let turn_dir = turn_receipts(home, &tenant, ctx.session(), turn);
                let key = content_hash(
                    &json!([turn_dir.file_name().and_then(|s| s.to_str()), call]).to_string(),
                );
                let db = GlobalDatabase::for_home(home).map_err(|_| FAILED)?;
                let store = GatewaySettingsStore::new(db).map_err(|_| FAILED)?;
                Ok(Scope { store, tenant, receipt: turn_dir.join(key) })
            }),
        }
    }

    async fn invoke(&self, input: Value) -> ResultOf<Value> {
        let scope = (self.resolve)()?;
        let fingerprint = content_hash(&json!([self.name(), input]).to_string());
        let (title, text) = match self.kind {
            NoteCreateKind::Memo => {
                let args: MemoArgs =
                    serde_json::from_value(input).map_err(|_| self.kind.invalid_message())?;
                if args.title.as_ref().is_some_and(|t| t.len() > MAX_TITLE_BYTES) {
                    return Err(self.kind.invalid_message());
                }
                (args.title, args.text)
            }
            NoteCreateKind::Sticky => {
                let args: StickyArgs =
                    serde_json::from_value(input).map_err(|_| self.kind.invalid_message())?;
                (None, args.text)
            }
        };
        if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
            return Err(self.kind.invalid_message());
        }
        let kind = self.kind;
        tokio::task::spawn_blocking(move || scope.persist(kind, &fingerprint, title, text))
            .await
            .map_err(|_| FAILED)?
    }
}

impl Scope {
    fn persist(
        &self,
        kind: NoteCreateKind,
        fingerprint: &str,
        title: Option<String>,
        text: String,
    ) -> ResultOf<Value> {
        if self.receipt.try_exists().map_err(|_| UNKNOWN)? {
            return self.reconcile(fingerprint);
        }
        fs::create_dir_all(self.receipt.parent().ok_or(UNKNOWN)?).map_err(|_| UNKNOWN)?;
        fs::create_dir(&self.receipt).map_err(|_| UNKNOWN)?;
        self.save("request", fingerprint)?;
        let value = match kind {
            NoteCreateKind::Memo => self
                .store
                .update(&self.tenant, MEMOS_NAMESPACE, self.tenant.user_id().as_ref(), |raw| {
                    match create_text_memo_in_raw(raw, title.as_deref(), text.clone()) {
                        Ok((created, encoded)) => {
                            let output = serde_json::to_value(created)?;
                            Ok((Ok(output), Some(encoded)))
                        }
                        Err(CreateNoteError::EmptyText) => {
                            Ok((Err(kind.invalid_message()), None))
                        }
                        Err(CreateNoteError::InvalidRevision | CreateNoteError::InvalidData) => {
                            Ok((Err(FAILED), None))
                        }
                    }
                })
                .map_err(|_| UNKNOWN)??,
            NoteCreateKind::Sticky => self
                .store
                .update(
                    &self.tenant,
                    STICKIES_NAMESPACE,
                    self.tenant.user_id().as_ref(),
                    |raw| match create_sticky_in_raw(raw, text.clone()) {
                        Ok((created, encoded)) => {
                            let output = serde_json::to_value(created)?;
                            Ok((Ok(output), Some(encoded)))
                        }
                        Err(CreateNoteError::EmptyText) => {
                            Ok((Err(kind.invalid_message()), None))
                        }
                        Err(CreateNoteError::InvalidRevision | CreateNoteError::InvalidData) => {
                            Ok((Err(FAILED), None))
                        }
                    },
                )
                .map_err(|_| UNKNOWN)??,
        };
        let _ = self.save("result", &value.to_string());
        Ok(value)
    }

    fn save(&self, key: &str, data: &str) -> ResultOf<()> {
        let mut file = fs::File::create_new(self.receipt.join(key)).map_err(|_| UNKNOWN)?;
        file.write_all(data.as_bytes()).and_then(|_| file.sync_all()).map_err(|_| UNKNOWN)
    }

    fn reconcile(&self, fingerprint: &str) -> ResultOf<Value> {
        let load = |key: &str| fs::read_to_string(self.receipt.join(key)).map_err(|_| UNKNOWN);
        if load("request")? != fingerprint {
            return Err(UNKNOWN);
        }
        let result = load("result")?;
        serde_json::from_str(&result).map_err(|_| UNKNOWN)
    }
}

#[async_trait]
impl Tool for NoteCreateTool {
    fn name(&self) -> &str {
        self.kind.key()
    }

    fn description(&self) -> &str {
        match self.kind {
            NoteCreateKind::Memo => {
                "Create a new text memo for the current user when requested. Only creating new memos is supported."
            }
            NoteCreateKind::Sticky => {
                "Create a new sticky note on the current user's board when requested. Only creating new sticky notes is supported."
            }
        }
    }

    fn parameters_schema(&self) -> Value {
        match self.kind {
            NoteCreateKind::Memo => json!({
                "type": "object",
                "properties": {
                    "title": {
                        "type": "string",
                        "description": "Optional single-line title for the memo."
                    },
                    "text": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Memo body content in Markdown or plain text."
                    }
                },
                "required": ["text"],
                "additionalProperties": false
            }),
            NoteCreateKind::Sticky => json!({
                "type": "object",
                "properties": {
                    "text": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Sticky note content in Markdown or plain text."
                    }
                },
                "required": ["text"],
                "additionalProperties": false
            }),
        }
    }

    fn to_audit_input(&self, input: &Value) -> Value {
        match self.kind {
            NoteCreateKind::Memo => json!({
                "title_bytes": input["title"].as_str().map_or(0, str::len),
                "text_bytes": input["text"].as_str().map_or(0, str::len),
            }),
            NoteCreateKind::Sticky => json!({
                "text_bytes": input["text"].as_str().map_or(0, str::len),
            }),
        }
    }

    async fn execute(&self, args: Value) -> anyhow::Result<ToolResult> {
        Ok(match self.invoke(args).await {
            Ok(value) => ToolResult { success: true, output: value.to_string(), error: None },
            Err(message) => {
                ToolResult { success: false, output: String::new(), error: Some(message.into()) }
            }
        })
    }
}
