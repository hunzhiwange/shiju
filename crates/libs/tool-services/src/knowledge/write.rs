use agent_config::runtime::Config;
use agent_knowledge::{
    import::{MAX_EXTRACTED_TEXT_BYTES, MAX_IMPORT_FILE_BYTES},
    runtime_store::knowledge_store_from_config,
    store::{SqliteKnowledgeStore, content_hash},
};
use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::future::BoxFuture;
use permission_runtime::next::Action;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::Arc,
};
use tool_context::{
    PermissionDecision, context::current_tool_use_context,
    decision::request_interactive_approval_with_display, host::ContextHost,
};
use tool_types::{Tool, ToolResult};
use vw_api_knowledge::{
    KnowledgeDocumentImportRequest, KnowledgeIndexingMode, KnowledgeRetrievalMode,
};

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;

const INVALID: &str = "Specify a unique dataset and valid import sources.";
const DENIED: &str = "Knowledge write not authorized.";
const UNKNOWN: &str = "Write outcome uncertain. Check datasets and documents before any new call.";
const MAX_ENTRIES: usize = 256;
const MAX_TOTAL: usize = 50 * 1024 * 1024;
type ResultOf<T> = Result<T, &'static str>;

#[derive(Clone, Copy, PartialEq)]
pub enum KnowledgeWriteAction {
    Create,
    Import,
}

#[derive(Clone)]
pub struct KnowledgeWriteTool {
    action: KnowledgeWriteAction,
    resolve: Arc<dyn Fn() -> ResultOf<Scope> + Send + Sync>,
}

#[derive(Clone)]
struct Scope {
    store: SqliteKnowledgeStore,
    root: Option<PathBuf>,
    receipt: PathBuf,
    allowed: Arc<dyn Fn(&str, &str) -> bool + Send + Sync>,
    approve: Arc<dyn Fn(Value) -> BoxFuture<'static, bool> + Send + Sync>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    name: Option<String>,
    dataset_id: Option<String>,
    draft: Option<String>,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    sync: bool,
}

impl KnowledgeWriteAction {
    fn key(self) -> &'static str {
        match self {
            Self::Create => "knowledge_create",
            Self::Import => "knowledge_import",
        }
    }
}

pub(super) fn turn_receipts(
    home: &Path,
    tenant: &vw_api_transport::TenantScope,
    session: &str,
    turn: &str,
) -> PathBuf {
    let key = content_hash(
        &json!([tenant.platform_id(), tenant.company_id(), tenant.user_id(), session, turn])
            .to_string(),
    );
    home.join("knowledge-write-receipts").join(key)
}

impl KnowledgeWriteTool {
    pub fn new<H: ContextHost>(action: KnowledgeWriteAction, config: Arc<Config>) -> Self {
        Self {
            action,
            resolve: Arc::new(move || {
                let ctx = current_tool_use_context::<H>().ok_or(DENIED)?;
                ctx.knowledge_dataset_ids().ok_or(DENIED)?;
                if ctx.is_delegated() || !H::can_act(ctx.security().ok_or(DENIED)?) {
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
                let store = knowledge_store_from_config((*config).clone(), home, tenant)
                    .map_err(|_| DENIED)?;
                let policy = ctx.clone();
                Ok(Scope {
                    store,
                    root: ctx.workspace_root().and_then(|p| p.canonicalize().ok()),
                    receipt: turn_dir.join(key),
                    allowed: Arc::new(move |path, absolute| {
                        let Some(security) = policy.security() else { return false };
                        [path, absolute].iter().all(|p| {
                            H::is_path_allowed(security, p)
                                && policy.native_permission_action("file_read", &["read".into()], p)
                                    == Action::Allow
                        })
                    }),
                    approve: Arc::new(move |display| {
                        let ctx = ctx.clone();
                        Box::pin(async move {
                            matches!(
                                request_interactive_approval_with_display::<H>(
                                    action.key(),
                                    PermissionDecision::ask(
                                        "Approve this knowledge write and its listed sources?",
                                        display.clone()
                                    ),
                                    &ctx,
                                    Some(display)
                                )
                                .await,
                                PermissionDecision::Allow { .. }
                            )
                        })
                    }),
                })
            }),
        }
    }

    async fn invoke(&self, input: Value) -> ResultOf<Value> {
        let scope = (self.resolve)()?;
        let fingerprint = content_hash(&json!([self.name(), input]).to_string());
        let args: Args = serde_json::from_value(input).map_err(|_| INVALID)?;
        let create = self.action == KnowledgeWriteAction::Create;
        let name = args.name.as_deref().map(str::trim);
        if (args.sync && (create || args.paths.is_empty()))
            || name.is_some() == args.dataset_id.is_some()
            || name == Some("")
            || (create && name.is_none())
            || (!create && args.paths.is_empty() && args.draft.is_none())
            || args
                .draft
                .as_ref()
                .is_some_and(|d| d.trim().is_empty() || d.len() > MAX_EXTRACTED_TEXT_BYTES)
            || args.paths.len() > MAX_ENTRIES
        {
            return Err(INVALID);
        }
        if scope.receipt.try_exists().map_err(|_| UNKNOWN)? {
            return scope.reconcile(&fingerprint, &args).await;
        }
        let mut matches = scope
            .store
            .list_datasets()
            .await
            .map_err(|_| DENIED)?
            .into_iter()
            .filter(|d| Some(d.name.as_str()) == name || Some(&d.id) == args.dataset_id.as_ref())
            .collect::<Vec<_>>();
        if matches.len() > 1 || (create && !matches.is_empty()) {
            return Ok(
                json!({"candidate_ids":matches.into_iter().map(|d|d.id).collect::<Vec<_>>(),"written":false}),
            );
        }
        let existing = matches.pop();
        if !create && existing.is_none() {
            return Err(INVALID);
        }
        let reader = scope.clone();
        let paths = args.paths.clone();
        let files = tokio::task::spawn_blocking(move || {
            let mut files = Vec::new();
            let mut seen = HashSet::new();
            for path in &paths {
                reader.collect(path, &mut files, &mut seen)?;
            }
            Ok::<_, &'static str>(files)
        })
        .await
        .map_err(|_| DENIED)??;
        if !args.paths.is_empty() && files.is_empty() && args.draft.is_none() {
            return Err(INVALID);
        }
        let remote = existing.as_ref().is_some_and(|d| {
            d.indexing_mode == KnowledgeIndexingMode::HighQuality
                || d.retrieval_mode != KnowledgeRetrievalMode::FullText
        });
        let display = json!({"name":existing.as_ref().map(|d|d.name.as_str()).or(name),
            "dataset_id":existing.as_ref().map(|d|&d.id),"create":create,
            "draft_bytes":args.draft.as_ref().map_or(0,String::len),
            "update_changed_workspace_documents":args.sync,"file_count":files.len(),"paths":args.paths,"files":files,
            "may_send_content_to_configured_embedding_provider":remote});
        if !(scope.approve)(display).await {
            return Err(DENIED);
        }
        // The native tool bridge drops its runtime as soon as execute returns.
        // Keep queued jobs on a shared worker that outlives individual calls.
        static INDEX_WORKER: std::sync::LazyLock<std::io::Result<tokio::runtime::Runtime>> =
            std::sync::LazyLock::new(|| {
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .thread_name("knowledge-index")
                    .enable_all()
                    .build()
            });
        let worker = INDEX_WORKER.as_ref().map_err(|_| "Knowledge index worker unavailable.")?;
        // Reserve before the first mutation, including when the caller is cancelled mid-write.
        fs::create_dir_all(scope.receipt.parent().ok_or(UNKNOWN)?).map_err(|_| UNKNOWN)?;
        fs::create_dir(&scope.receipt).map_err(|_| UNKNOWN)?;
        scope.save("request", &fingerprint)?;
        let id = match existing {
            Some(dataset) => dataset.id,
            None => {
                scope
                    .store
                    .create_dataset(
                        serde_json::from_value(json!({"name":name})).map_err(|_| INVALID)?,
                    )
                    .await
                    .map_err(|_| UNKNOWN)?
                    .id
            }
        };
        scope.save("dataset", &id)?;
        let existing_files = if !files.is_empty() && !create {
            scope.store.list_documents(id.clone()).await.map_err(|_| UNKNOWN)?
        } else {
            Vec::new()
        };
        let mut seen_files = std::collections::HashMap::new();
        let mut total = 0;
        let mut items = Vec::new();
        if let Some(draft) = args.draft {
            total = draft.len();
            items.push(scope.enqueue(&id, "draft.md", draft.as_bytes(), 0).await);
        }
        for (index, path) in files.iter().enumerate() {
            let reader = scope.clone();
            let source = path.clone();
            let read = tokio::task::spawn_blocking(move || reader.read(&source, MAX_TOTAL - total))
                .await
                .unwrap_or(Err(DENIED));
            let mut item = match read {
                Ok((filename, bytes)) => {
                    total += bytes.len();
                    let encoded = STANDARD.encode(bytes);
                    let digest = content_hash(&encoded);
                    let source = content_hash(
                        &scope.root.as_ref().ok_or(DENIED)?.join(path).to_string_lossy(),
                    );
                    let mut matches = existing_files
                        .iter()
                        .filter(|doc| doc.metadata["workspace_source"] == source);
                    let previous = matches.next();
                    let duplicate = existing_files.iter().find(|doc| {
                        doc.metadata["workspace_digest"] == digest
                            && doc.enabled
                            && doc.status == vw_api_knowledge::KnowledgeDocumentStatus::Completed
                    });
                    let body = KnowledgeDocumentImportRequest {
                        filename,
                        mime_type: None,
                        content_base64: encoded,
                        enabled: true,
                        metadata: json!({"chat_write":scope.receipt.file_name().and_then(|s|s.to_str()),"source_index":index+1,"workspace_source":source,"workspace_digest":digest}),
                    };
                    if matches.next().is_some() {
                        json!({"error":"Multiple documents match this source. Resolve duplicates first."})
                    } else if let Some(doc) = previous {
                        if !doc.enabled
                            || doc.status != vw_api_knowledge::KnowledgeDocumentStatus::Completed
                            || doc.name != body.filename
                        {
                            json!({"error":"Source document unavailable, renamed or indexing."})
                        } else if doc.metadata["workspace_digest"] == digest {
                            json!({"document_id":doc.id,"unchanged":true})
                        } else if !args.sync {
                            json!({"error":"Source changed. Request sync approval to update."})
                        } else {
                            match scope.store.refresh_import(doc.clone(), body).await {
                                Ok(()) => json!({"document_id":doc.id,"updated":true}),
                                Err(_) => json!({"error":UNKNOWN}),
                            }
                        }
                    } else if let Some(doc) = duplicate {
                        json!({"document_id":doc.id,"duplicate":true})
                    } else if let Some(first) = seen_files.get(&digest) {
                        json!({"duplicate_of_file_index":first})
                    } else {
                        let result = scope.submit(&id, body).await;
                        if result["job_id"].is_string() {
                            seen_files.insert(digest, index);
                        }
                        result
                    }
                }
                Err(error) => json!({"error":error}),
            };
            item["file_index"] = json!(index);
            items.push(item);
        }
        if items.iter().any(|i| i.get("job_id").is_some()) {
            let store = scope.store.clone();
            worker.spawn(async move {
                while let Ok(Some(_)) = store.process_next_index_job().await {}
            });
        }
        scope.save_result(&id, items)
    }
}

impl Scope {
    fn save_result(&self, id: &str, items: Vec<Value>) -> ResultOf<Value> {
        let failed = items.iter().filter(|i| i.get("error").is_some()).count();
        let queued = items.iter().filter(|item| item["job_id"].is_string()).count();
        let mut result = json!({"dataset_id":id,"items":items,"failed":failed,"queued":queued});
        // Status checks need the confirmed job IDs even when another enqueue is uncertain.
        if items.iter().any(|item| item["error"] == UNKNOWN) {
            result["warning"] = json!(UNKNOWN);
        }
        self.save("result", &result.to_string())?;
        Ok(result)
    }

    fn save(&self, key: &str, data: &str) -> ResultOf<()> {
        let mut file = fs::File::create_new(self.receipt.join(key)).map_err(|_| UNKNOWN)?;
        file.write_all(data.as_bytes()).and_then(|_| file.sync_all()).map_err(|_| UNKNOWN)
    }

    async fn reconcile(&self, fingerprint: &str, args: &Args) -> ResultOf<Value> {
        let load = |key: &str| fs::read_to_string(self.receipt.join(key)).map_err(|_| UNKNOWN);
        if load("request")? != fingerprint {
            return Err(UNKNOWN);
        }
        let Ok(id) = load("dataset") else {
            // A cancelled create may have committed before the ID was recorded.
            let candidates = self
                .store
                .list_datasets()
                .await
                .map_err(|_| UNKNOWN)?
                .into_iter()
                .filter(|d| {
                    Some(d.name.as_str()) == args.name.as_deref().map(str::trim)
                        || Some(&d.id) == args.dataset_id.as_ref()
                })
                .map(|d| d.id)
                .collect::<Vec<_>>();
            return Ok(json!({"candidate_ids":candidates,"warning":UNKNOWN}));
        };
        self.store.get_dataset(id.clone()).await.map_err(|_| UNKNOWN)?;
        let mut receipt = json!({"dataset_id":id,"warning":UNKNOWN});
        if let Ok(result) = load("result")
            && let Ok(value) = serde_json::from_str::<Value>(&result)
            && value["dataset_id"] == id
        {
            if value["warning"] != UNKNOWN {
                return Ok(value);
            }
            receipt = value;
        }
        let docs = self.store.list_documents(id.clone()).await.map_err(|_| UNKNOWN)?;
        let found = docs
            .into_iter()
            .filter(|doc| {
                doc.metadata["chat_write"].as_str()
                    == self.receipt.file_name().and_then(|s| s.to_str())
            })
            .map(|doc| doc.id)
            .collect::<Vec<_>>();
        receipt["confirmed_document_ids"] = json!(found);
        Ok(receipt)
    }

    async fn enqueue(&self, id: &str, filename: &str, bytes: &[u8], index: usize) -> Value {
        let body = KnowledgeDocumentImportRequest {
            filename: filename.into(),
            mime_type: None,
            content_base64: STANDARD.encode(bytes),
            metadata: json!({"chat_write":self.receipt.file_name().and_then(|s|s.to_str()),"source_index":index}),
            enabled: true,
        };
        self.submit(id, body).await
    }

    async fn submit(&self, id: &str, body: KnowledgeDocumentImportRequest) -> Value {
        match self.store.enqueue_import(id.into(), body).await {
            Ok(queued) => json!({"document_id":queued.document.id,"job_id":queued.job.id}),
            Err(_) => json!({"error":UNKNOWN}),
        }
    }

    fn checked(&self, path: &str) -> ResultOf<PathBuf> {
        let root = self.root.as_ref().ok_or(DENIED)?;
        if path.is_empty()
            || Path::new(path)
                .components()
                .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(DENIED);
        }
        let full = root.join(path);
        if !(self.allowed)(path, full.to_str().ok_or(DENIED)?)
            || full.canonicalize().map_err(|_| DENIED)? != full
        {
            return Err(DENIED);
        }
        Ok(full)
    }

    fn collect(
        &self,
        path: &str,
        files: &mut Vec<String>,
        seen: &mut HashSet<PathBuf>,
    ) -> ResultOf<()> {
        if !seen.insert(PathBuf::from(path)) {
            return Ok(());
        }
        if seen.len() > MAX_ENTRIES {
            return Err("Too many workspace entries. Narrow the selection.");
        }
        if self.checked(path).is_ok_and(|p| p.is_dir()) {
            let root = self.root.as_ref().ok_or(DENIED)?;
            for entry in agent_files::list(root, Some(path)).map_err(|_| DENIED)? {
                self.collect(&entry.path, files, seen)?;
            }
        } else {
            files.push(path.into())
        }
        Ok(())
    }

    fn read(&self, path: &str, remaining: usize) -> ResultOf<(String, Vec<u8>)> {
        let full = self.checked(path)?;
        let meta = full.symlink_metadata().map_err(|_| DENIED)?;
        let limit = remaining.min(MAX_IMPORT_FILE_BYTES);
        if !meta.is_file() || meta.len() > limit as u64 {
            return Err("Invalid file or import size limit exceeded.");
        }
        let filename = full.file_name().and_then(|s| s.to_str()).ok_or(INVALID)?.to_owned();
        let ext = full.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        let bytes = match ext.as_str() {
            "txt" | "md" | "mdx" | "markdown" => {
                agent_files::read_text(self.root.as_ref().ok_or(DENIED)?, path)
                    .map_err(|_| DENIED)?
                    .into_bytes()
            }
            "pdf" => {
                let mut data = Vec::new();
                fs::File::open(&full)
                    .map_err(|_| DENIED)?
                    .take(limit as u64 + 1)
                    .read_to_end(&mut data)
                    .map_err(|_| DENIED)?;
                if !data.starts_with(b"%PDF-") {
                    return Err("Invalid PDF.");
                }
                data
            }
            _ => return Err("Unsupported format."),
        };
        if bytes.is_empty()
            || bytes.len() > limit
            || (ext != "pdf" && bytes.len() > MAX_EXTRACTED_TEXT_BYTES)
        {
            return Err("Empty or oversized file.");
        }
        self.checked(path)?;
        Ok((filename, bytes))
    }
}

#[async_trait]
impl Tool for KnowledgeWriteTool {
    fn name(&self) -> &str {
        self.action.key()
    }
    fn description(&self) -> &str {
        match self.action {
            KnowledgeWriteAction::Create => {
                "Create a local dataset and optionally queue the user-selected draft and workspace files in that new dataset. Requires approval."
            }
            KnowledgeWriteAction::Import => {
                "Import a draft or workspace files only when the user requests it. Supply a dataset_id or unique name. For a request to write to the selected base, use knowledge_list to identify the target. Requires approval. Verify uncertain results before retrying."
            }
        }
    }
    fn parameters_schema(&self) -> Value {
        let mut props = json!({"name":{"type":"string","minLength":1,"description":"Exact dataset name."},
            "draft":{"type":"string","description":"User-provided text or an explicitly requested summary in Markdown."},
            "paths":{"type":"array","maxItems":MAX_ENTRIES,"items":{"type":"string"},"description":"Workspace-relative files or recursive directories. TXT, Markdown or PDF. file_index refers to the expanded list."}});
        let mut required = vec![];
        if self.action == KnowledgeWriteAction::Create {
            required.push("name")
        } else {
            props["sync"] = json!({"type":"boolean","description":"Only when explicitly requested, update changed files previously imported from the same workspace paths. Never removes missing files."});
            props["dataset_id"] = json!({"type":"string","description":"Exact ID instead of name."})
        }
        json!({"type":"object","properties":props,"required":required,"additionalProperties":false})
    }
    fn to_audit_input(&self, input: &Value) -> Value {
        json!({"path_count":input["paths"].as_array().map_or(0,Vec::len),"draft_bytes":input["draft"].as_str().map_or(0,str::len)})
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
