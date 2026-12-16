use agent_config::runtime::Config;
use agent_knowledge::{runtime_store::knowledge_store_from_config, store::SqliteKnowledgeStore};
use async_trait::async_trait;
use futures_util::future::BoxFuture;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc};
use tool_context::{
    PermissionDecision, context::current_tool_use_context,
    decision::request_interactive_approval_with_display, host::ContextHost,
};
use tool_types::{Tool, ToolResult};
use vw_api_knowledge::{
    KnowledgeDocumentStatus as DocumentStatus, KnowledgeIndexJobStatus, KnowledgeIndexingMode,
    KnowledgeRetrievalMode,
};

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;

const DENIED: &str = "Knowledge target unavailable or outside the authorized scope.";
const INVALID: &str = "Provide a job_id or a dataset_id and document_id for status. Reindex requires a selected dataset_id and optional document_id.";
type ResultOf<T> = Result<T, &'static str>;

#[derive(Clone, Copy, PartialEq)]
pub enum KnowledgeIndexAction {
    Status,
    Reindex,
}

#[derive(Clone)]
pub struct KnowledgeIndexTool {
    action: KnowledgeIndexAction,
    resolve: Arc<dyn Fn() -> ResultOf<Scope> + Send + Sync>,
}

#[derive(Clone)]
struct Scope {
    store: SqliteKnowledgeStore,
    selected: Vec<String>,
    receipts: Option<PathBuf>,
    approve: Arc<dyn Fn(Value) -> BoxFuture<'static, bool> + Send + Sync>,
    cancelled: Arc<dyn Fn() -> bool + Send + Sync>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    dataset_id: Option<String>,
    document_id: Option<String>,
    job_id: Option<String>,
}

impl KnowledgeIndexTool {
    pub fn new<H: ContextHost>(action: KnowledgeIndexAction, config: Arc<Config>) -> Self {
        Self {
            action,
            resolve: Arc::new(move || {
                let ctx = current_tool_use_context::<H>().ok_or(DENIED)?;
                let selected = ctx.knowledge_dataset_ids().ok_or(DENIED)?.to_vec();
                if action == KnowledgeIndexAction::Reindex
                    && (ctx.is_delegated() || !H::can_act(ctx.security().ok_or(DENIED)?))
                {
                    return Err(DENIED);
                }
                let home = &agent_paths::paths().home;
                let tenant = ctx.tenant_scope();
                let receipts = ctx
                    .turn_id()
                    .filter(|id| !id.trim().is_empty() && !ctx.is_delegated())
                    .map(|turn| super::write::turn_receipts(home, &tenant, ctx.session(), turn));
                let store = knowledge_store_from_config((*config).clone(), home, tenant)
                    .map_err(|_| DENIED)?;
                let abort = ctx.abort_token().cloned();
                Ok(Scope {
                    store,
                    selected,
                    receipts,
                    cancelled: Arc::new(move || abort.as_ref().is_some_and(|a| a.is_cancelled())),
                    approve: Arc::new(move |display| {
                        let ctx = ctx.clone();
                        Box::pin(async move {
                            matches!(
                                request_interactive_approval_with_display::<H>(
                                    "knowledge_reindex",
                                    PermissionDecision::ask(
                                        "Approve rebuilding the listed knowledge index?",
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
        let args: Args = serde_json::from_value(input).map_err(|_| INVALID)?;
        if [&args.dataset_id, &args.document_id, &args.job_id]
            .into_iter()
            .flatten()
            .any(|id| id.trim().is_empty())
        {
            return Err(INVALID);
        }
        let scope = (self.resolve)()?;
        match self.action {
            KnowledgeIndexAction::Status => scope.status(args).await,
            KnowledgeIndexAction::Reindex => scope.reindex(args).await,
        }
    }
}

impl Scope {
    async fn status(&self, args: Args) -> ResultOf<Value> {
        let (dataset, document, job) = if let Some(id) = args.job_id {
            let job = self.store.get_index_job(id.clone()).await.map_err(|_| DENIED)?;
            if job.id != id
                || args.dataset_id.is_some_and(|d| d != job.dataset_id)
                || args.document_id.is_some_and(|d| d != job.document_id)
            {
                return Err(DENIED);
            }
            if !self.selected.contains(&job.dataset_id) {
                let dir = self.receipts.clone().ok_or(DENIED)?;
                let expected = job.clone();
                let approved = tokio::task::spawn_blocking(move || {
                    let Ok(entries) = std::fs::read_dir(dir) else { return false };
                    entries.flatten().any(|entry| {
                        let Ok(data) = std::fs::read(entry.path().join("result")) else {
                            return false;
                        };
                        let Ok(result) = serde_json::from_slice::<Value>(&data) else {
                            return false;
                        };
                        result["dataset_id"] == expected.dataset_id
                            && result["items"].as_array().is_some_and(|items| {
                                items.iter().any(|item| {
                                    item["job_id"] == expected.id
                                        && item["document_id"] == expected.document_id
                                })
                            })
                    })
                })
                .await
                .map_err(|_| DENIED)?;
                if !approved {
                    return Err(DENIED);
                }
            }
            (job.dataset_id, job.document_id, Some((id, job.status)))
        } else {
            let dataset = args.dataset_id.ok_or(INVALID)?;
            if !self.selected.contains(&dataset) {
                return Err(DENIED);
            }
            (dataset, args.document_id.ok_or(INVALID)?, None)
        };
        let doc = self
            .store
            .list_documents(dataset.clone())
            .await
            .map_err(|_| DENIED)?
            .into_iter()
            .find(|d| d.id == document && d.dataset_id == dataset)
            .ok_or(DENIED)?;
        let mut result = json!({
            "dataset_id":dataset,"document_id":document,"document_status":doc.status,
            "status":doc.status,"retryable":doc.status==DocumentStatus::Failed
        });
        if let Some((id, status)) = job {
            result["job_id"] = json!(id);
            result["status"] = json!(status);
            result["retryable"] = json!(status == KnowledgeIndexJobStatus::Failed);
        }
        if result["retryable"] == true {
            result["retry_action"] = json!(if doc.char_count == 0 {
                "correct_source_and_import"
            } else {
                "reindex_document"
            });
        }
        Ok(result)
    }

    async fn reindex(&self, args: Args) -> ResultOf<Value> {
        if args.job_id.is_some() {
            return Err(INVALID);
        }
        let id = args.dataset_id.ok_or(INVALID)?;
        if !self.selected.contains(&id) {
            return Err(DENIED);
        }
        let dataset = self.store.get_dataset(id.clone()).await.map_err(|_| DENIED)?;
        // Snapshot before approval: rebuilding changes the list's updated_at ordering.
        let mut docs = self.store.list_documents(id.clone()).await.map_err(|_| DENIED)?;
        docs.retain(|d| {
            d.dataset_id == id && args.document_id.as_ref().is_none_or(|doc| doc == &d.id)
        });
        if args.document_id.is_some() && docs.is_empty() {
            return Err(DENIED);
        }
        let remote = dataset.indexing_mode == KnowledgeIndexingMode::HighQuality
            || dataset.retrieval_mode != KnowledgeRetrievalMode::FullText;
        let display = json!({
            "dataset_id":id, "name":dataset.name, "document_id":args.document_id,
            "document_count":docs.len(), "may_send_content_to_configured_embedding_provider":remote
        });
        if !(self.approve)(display).await {
            return Err(DENIED);
        }
        // Approval can remain open while the user changes the dataset or archives a document.
        let current = self.store.get_dataset(id.clone()).await.map_err(|_| DENIED)?;
        if current.indexing_mode != dataset.indexing_mode
            || current.retrieval_mode != dataset.retrieval_mode
            || current.embedding_model != dataset.embedding_model
        {
            return Err(DENIED);
        }
        let approved = docs.into_iter().map(|d| d.id).collect::<std::collections::HashSet<_>>();
        let mut docs = self.store.list_documents(id.clone()).await.map_err(|_| DENIED)?;
        docs.retain(|d| d.dataset_id == id && approved.contains(&d.id));
        if docs.len() != approved.len() {
            return Err(DENIED);
        }
        let (mut succeeded, mut failed, mut skipped) = (0usize, 0usize, 0usize);
        let mut details = Vec::new();
        'batch: for batch in docs.chunks(32) {
            for doc in batch {
                if (self.cancelled)() {
                    break 'batch;
                }
                let outcome = if doc.archived_at_ms.is_some()
                    || matches!(
                        doc.status,
                        DocumentStatus::Archived
                            | DocumentStatus::Pending
                            | DocumentStatus::Processing
                    ) {
                    skipped += 1;
                    json!({"document_id":doc.id,"status":doc.status,"skipped":true})
                } else if doc.status == DocumentStatus::Failed && doc.char_count == 0 {
                    failed += 1;
                    json!({"document_id":doc.id,"status":"failed","retry_action":"correct_source_and_import"})
                } else {
                    match self.store.reindex_document(doc.id.clone()).await {
                        Ok(updated)
                            if matches!(
                                updated.status,
                                DocumentStatus::Completed | DocumentStatus::Disabled
                            ) =>
                        {
                            succeeded += 1;
                            if args.document_id.is_none() {
                                continue;
                            }
                            json!({"document_id":doc.id,"status":updated.status,"chunk_count":updated.chunk_count})
                        }
                        _ => {
                            failed += 1;
                            json!({"document_id":doc.id,"status":"failed","retry_action":"check_document_then_reindex"})
                        }
                    }
                };
                if details.len() < 32 {
                    details.push(outcome)
                }
            }
            tokio::task::yield_now().await;
        }
        let remaining = docs.len() - succeeded - failed - skipped;
        Ok(
            json!({"dataset_id":id,"total":docs.len(),"succeeded":succeeded,"failed":failed,"skipped":skipped,"remaining":remaining,"cancelled":remaining>0,"items":details,"truncated":failed+skipped>details.len()}),
        )
    }
}

#[async_trait]
impl Tool for KnowledgeIndexTool {
    fn name(&self) -> &str {
        if self.is_read_only() { "knowledge_status" } else { "knowledge_reindex" }
    }
    fn is_read_only(&self) -> bool {
        self.action == KnowledgeIndexAction::Status
    }
    fn description(&self) -> &str {
        if self.is_read_only() {
            "Check one import job_id or selected dataset_id and document_id once. Queued and processing are unfinished. Do not poll repeatedly."
        } else {
            "Rebuild one document or, if document_id is omitted, the entire selected dataset after approval. Check failed, skipped and remaining counts."
        }
    }
    fn parameters_schema(&self) -> Value {
        let id = json!({"type":"string","minLength":1});
        let mut props = json!({"dataset_id":id,"document_id":id});
        let mut required = vec![];
        if self.is_read_only() {
            props["job_id"] = id
        } else {
            required.push("dataset_id")
        }
        json!({"type":"object","properties":props,"required":required,"additionalProperties":false})
    }
    fn to_audit_input(&self, input: &Value) -> Value {
        json!({"single_document":input.get("document_id").is_some(),"job":input.get("job_id").is_some()})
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
