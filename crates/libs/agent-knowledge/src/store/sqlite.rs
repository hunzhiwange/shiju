use crate::chunker::{chunk_text, chunk_text_with_limits};
use crate::fusion::{RetrievalSource, RetrievedCandidate};
use gateway_error::ApiError;
use agent_database::global_database::GlobalDatabase;
use agent_database::global_database::config::DatabaseProvider;
use crate::embeddings::{EmbeddingProvider, NoopEmbedding};
use crate::vector;

use rusqlite::{
    Connection, OptionalExtension, Transaction, TransactionBehavior, params, params_from_iter,
};
use serde_json::{Value, json};

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use uuid::Uuid;
use vw_api_transport::TenantScope;
use vw_api_knowledge::{
    KnowledgeChunkDto, KnowledgeChunkType, KnowledgeChunkingMode,
    KnowledgeDatasetCreateRequest, KnowledgeDatasetDto, KnowledgeDocumentCreateRequest,
    KnowledgeDocumentDto, KnowledgeDocumentImportQueuedResponse, KnowledgeDocumentImportRequest,
    KnowledgeDocumentListQuery, KnowledgeDocumentPatchRequest, KnowledgeDocumentStatus,
    KnowledgeDocumentsBatchAction, KnowledgeDocumentsBatchActionRequest, KnowledgeIndexJobDto,
    KnowledgeIndexJobStatus, KnowledgeIndexingMode, KnowledgeMatchType, KnowledgeRetrievalMode,
    KnowledgeRetrieveRequest, KnowledgeRetrieveResponse, KnowledgeRuntimeStatus,
};

use super::*;
use super::postgres::PostgresKnowledgeStore;

const KNOWLEDGE_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS knowledge_datasets (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    chunking_mode TEXT NOT NULL DEFAULT 'general',
    indexing_mode TEXT NOT NULL,
    retrieval_mode TEXT NOT NULL,
    keyword_count INTEGER NOT NULL DEFAULT 10,
    top_k INTEGER NOT NULL DEFAULT 10,
    score_threshold_enabled INTEGER NOT NULL DEFAULT 0,
    score_threshold REAL NOT NULL DEFAULT 0.15,
    rerank_enabled INTEGER NOT NULL DEFAULT 0,
    embedding_model TEXT,
    rerank_model TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (platform_id, company_id, id)
);

CREATE TABLE IF NOT EXISTS knowledge_documents (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    id TEXT NOT NULL,
    dataset_id TEXT NOT NULL,
    name TEXT NOT NULL,
    content TEXT NOT NULL,
    metadata_json TEXT NOT NULL,
    enabled INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'completed',
    error_message TEXT NOT NULL DEFAULT '',
    content_hash TEXT NOT NULL DEFAULT '',
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (platform_id, company_id, id),
    FOREIGN KEY(platform_id, company_id, dataset_id)
        REFERENCES knowledge_datasets(platform_id, company_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS knowledge_index_jobs (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    id TEXT NOT NULL,
    dataset_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    status TEXT NOT NULL,
    error_message TEXT NOT NULL DEFAULT '',
    payload_kind TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    started_at_ms INTEGER,
    attempt_count INTEGER NOT NULL DEFAULT 0,
    retry_after_ms INTEGER NOT NULL DEFAULT 0,
    lease_expires_at_ms INTEGER NOT NULL DEFAULT 0,
    finished_at_ms INTEGER,
    PRIMARY KEY (platform_id, company_id, id),
    FOREIGN KEY(platform_id, company_id, dataset_id)
        REFERENCES knowledge_datasets(platform_id, company_id, id) ON DELETE CASCADE,
    FOREIGN KEY(platform_id, company_id, document_id)
        REFERENCES knowledge_documents(platform_id, company_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS knowledge_chunks (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    id TEXT NOT NULL,
    dataset_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    ordinal INTEGER NOT NULL,
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    metadata_json TEXT NOT NULL,
    chunk_type TEXT NOT NULL DEFAULT 'text',
    start_at INTEGER NOT NULL DEFAULT 0,
    end_at INTEGER NOT NULL DEFAULT 0,
    parent_chunk_id TEXT,
    prev_chunk_id TEXT,
    next_chunk_id TEXT,
    context_header TEXT NOT NULL DEFAULT '',
    index_content_hash TEXT NOT NULL DEFAULT '',
    embedding BLOB,
    enabled INTEGER NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (platform_id, company_id, id),
    FOREIGN KEY(platform_id, company_id, dataset_id)
        REFERENCES knowledge_datasets(platform_id, company_id, id) ON DELETE CASCADE,
    FOREIGN KEY(platform_id, company_id, document_id)
        REFERENCES knowledge_documents(platform_id, company_id, id) ON DELETE CASCADE
);

CREATE VIRTUAL TABLE IF NOT EXISTS knowledge_chunks_fts USING fts5(
    platform_id UNINDEXED,
    company_id UNINDEXED,
    chunk_id UNINDEXED,
    dataset_id UNINDEXED,
    document_id UNINDEXED,
    title,
    content,
    tokenize = 'unicode61'
);

CREATE INDEX IF NOT EXISTS knowledge_documents_dataset_idx
ON knowledge_documents(platform_id, company_id, dataset_id);

CREATE INDEX IF NOT EXISTS knowledge_index_jobs_dataset_idx
ON knowledge_index_jobs(platform_id, company_id, dataset_id);

CREATE INDEX IF NOT EXISTS knowledge_index_jobs_document_idx
ON knowledge_index_jobs(platform_id, company_id, document_id);

CREATE INDEX IF NOT EXISTS knowledge_index_jobs_status_idx
ON knowledge_index_jobs(platform_id, company_id, status, created_at_ms);

CREATE INDEX IF NOT EXISTS knowledge_chunks_dataset_idx
ON knowledge_chunks(platform_id, company_id, dataset_id);

CREATE INDEX IF NOT EXISTS knowledge_chunks_document_idx
ON knowledge_chunks(platform_id, company_id, document_id);

CREATE TABLE IF NOT EXISTS knowledge_embedding_cache (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    embedding BLOB NOT NULL,
    created_at_ms INTEGER NOT NULL,
    accessed_at_ms INTEGER NOT NULL,
    PRIMARY KEY (platform_id, company_id, content_hash)
);
"#;

const KNOWLEDGE_EMBEDDING_REQUEST_INTERVAL: Duration = Duration::from_millis(1_200);

#[derive(Clone)]
pub struct SqliteKnowledgeStore {
    database: GlobalDatabase,
    tenant: TenantScope,
    embedder: Arc<dyn EmbeddingProvider>,
    embedding_model: Option<String>,
    vector_weight: f32,
    keyword_weight: f32,
    embedding_cache_size: usize,
    embedding_request_interval: Duration,
    last_embedding_request_at: Arc<Mutex<Option<Instant>>>,
}

impl SqliteKnowledgeStore {
    pub fn new(database: GlobalDatabase, tenant: TenantScope) -> Result<Self, ApiError> {
        Self::with_embedder(database, tenant, Arc::new(NoopEmbedding), None, 0.7, 0.3, 10_000)
    }

    pub fn with_embedder(
        database: GlobalDatabase,
        tenant: TenantScope,
        embedder: Arc<dyn EmbeddingProvider>,
        embedding_model: Option<String>,
        vector_weight: f32,
        keyword_weight: f32,
        embedding_cache_size: usize,
    ) -> Result<Self, ApiError> {
        match database.provider() {
            DatabaseProvider::Sqlite => database.initialize_schema(|connection| {
                reject_unscoped_knowledge_schema(connection)?;
                connection.execute_batch(KNOWLEDGE_SCHEMA)?;
                migrate_schema(connection, &tenant)?;
                if !connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='knowledge_han_v1')",
                    [],
                    |row| row.get::<_, bool>(0),
                )? {
                    connection.create_scalar_function(
                        "knowledge_index_text",
                        2,
                        rusqlite::functions::FunctionFlags::SQLITE_UTF8,
                        |ctx| Ok(indexed_text(&ctx.get::<String>(0)?, &ctx.get::<String>(1)?)),
                    )?;
                    connection.execute_batch(
                        "SAVEPOINT han_index;
                        UPDATE knowledge_chunks_fts SET content=knowledge_index_text(title,content);
                        CREATE TABLE knowledge_han_v1(version INTEGER);
                        RELEASE han_index;",
                    )?;
                }
                Ok(())
            }),
            DatabaseProvider::Postgres => agent_database::global_database::run_sync_database(|| {
                PostgresKnowledgeStore::new(database.clone()).map(|_| ())
            }),
        }
        .map_err(|error| {
            ApiError::internal(format!("initialize knowledge database failed: {error}"))
        })?;

        Ok(Self {
            database,
            tenant,
            embedder,
            embedding_model,
            vector_weight,
            keyword_weight,
            embedding_cache_size,
            embedding_request_interval: KNOWLEDGE_EMBEDDING_REQUEST_INTERVAL,
            last_embedding_request_at: Arc::new(Mutex::new(None)),
        })
    }

    pub fn status(&self) -> KnowledgeRuntimeStatus {
        let mut notes = BTreeMap::new();
        if self.embedder.dimensions() == 0 {
            notes.insert(
                "vector".to_string(),
                "embedding provider is configured as none".to_string(),
            );
        }
        notes.insert("rerank".to_string(), "local deterministic reranker is available".to_string());
        let vector_enabled = self.embedder.dimensions() > 0;
        if vector_enabled {
            notes.insert(
                "embedding_request_interval_ms".to_string(),
                self.embedding_request_interval.as_millis().to_string(),
            );
        }
        KnowledgeRuntimeStatus {
            full_text: true,
            vector: vector_enabled,
            hybrid: vector_enabled,
            rerank: true,
            notes,
        }
    }

    pub async fn list_datasets(&self) -> Result<Vec<KnowledgeDatasetDto>, ApiError> {
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), list_datasets_blocking).await
    }

    pub async fn get_dataset(&self, dataset_id: String) -> Result<KnowledgeDatasetDto, ApiError> {
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            get_dataset_blocking(path, &tenant, &dataset_id)
        })
        .await
    }

    async fn for_model(&self, requested: Option<&str>) -> Result<Self, ApiError> {
        let Some(id) = requested.and_then(|value| value.strip_prefix("catalog:")) else {
            return Ok(self.clone());
        };
        let mut store = self.clone();
        store.embedder = Arc::from(crate::embeddings::catalog::resolve(
            id, if self.embedder.dimensions() == 0 {
                agent_config::runtime::get().await.knowledge.embedding_dimensions
            } else {
                self.embedder.dimensions()
            },
        ).await.map_err(|_| ApiError::bad_request("selected embedding model is unavailable"))?);
        store.embedding_model = requested.map(str::to_owned);
        Ok(store)
    }

    pub async fn create_dataset(
        &self,
        body: KnowledgeDatasetCreateRequest,
    ) -> Result<KnowledgeDatasetDto, ApiError> {
        let store = self.for_model(body.embedding_model.as_deref()).await?;
        validate_dataset_request(
            &body,
            store.embedder.dimensions() > 0,
            store.embedding_model.as_deref(),
        )?;
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            create_dataset_blocking(path, &tenant, body)
        })
        .await
    }

    pub async fn delete_dataset(
        &self,
        dataset_id: String,
    ) -> Result<KnowledgeDatasetDto, ApiError> {
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            delete_dataset_blocking(path, &tenant, &dataset_id)
        })
        .await
    }

    pub async fn list_documents(
        &self,
        dataset_id: String,
    ) -> Result<Vec<KnowledgeDocumentDto>, ApiError> {
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            list_documents_blocking(path, &tenant, &dataset_id)
        })
        .await
    }

    pub async fn list_documents_with_query(
        &self,
        dataset_id: String,
        query: KnowledgeDocumentListQuery,
    ) -> Result<Vec<KnowledgeDocumentDto>, ApiError> {
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            list_documents_with_query_blocking(path, &tenant, &dataset_id, &query)
        })
        .await
    }

    pub async fn list_chunks(
        &self,
        document_id: String,
    ) -> Result<Vec<KnowledgeChunkDto>, ApiError> {
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            list_chunks_blocking(path, &tenant, &document_id)
        })
        .await
    }

    pub async fn create_document(
        &self,
        dataset_id: String,
        body: KnowledgeDocumentCreateRequest,
    ) -> Result<KnowledgeDocumentDto, ApiError> {
        validate_document_request(&body)?;
        let dataset = self.get_dataset(dataset_id.clone()).await?;
        let prepared_chunks = self.prepare_index_chunks(&dataset, &body).await?;

        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            create_document_blocking(path, &tenant, &dataset_id, body, prepared_chunks)
        })
        .await
    }

    /// Prepare outside the write transaction. Preserve the old index if parsing,
    /// embedding, or the optimistic version check fails.
    pub async fn refresh_import(
        &self,
        previous: KnowledgeDocumentDto,
        import: KnowledgeDocumentImportRequest,
    ) -> Result<(), ApiError> {
        validate_import_enqueue_request(&import)?;
        let dataset = self.get_dataset(previous.dataset_id.clone()).await?;
        let body =
            tokio::task::spawn_blocking(move || crate::import::parse_document_import(import))
                .await
                .map_err(|_| ApiError::internal("knowledge import parser failed"))??
                .create;
        let chunks = self.prepare_index_chunks(&dataset, &body).await?;
        spawn_store_task(self.database.clone(), self.tenant.clone(), move |db, tenant| {
            if db.provider() == DatabaseProvider::Postgres {
                return PostgresKnowledgeStore::new(db)
                    .and_then(|store| store.refresh_import(&tenant, &previous, &body, chunks))
                    .map_err(database_error);
            }
            let mut conn = db.connect().map_err(database_error)?;
            let tx = conn.transaction().map_err(sql_error)?;
            let now = now_ms();
            let changed = tx
                .execute(
                    "UPDATE knowledge_documents SET content=?1, metadata_json=?2, content_hash=?3,
             char_count=?4, updated_at_ms=?5 WHERE platform_id=?6 AND company_id=?7 AND
             dataset_id=?8 AND id=?9 AND updated_at_ms=?10 AND content_hash=?11 AND enabled=1
             AND status='completed' AND name=?12",
                    params![
                        body.content,
                        body.metadata.to_string(),
                        content_hash(&body.content),
                        unicode_char_count(&body.content),
                        now,
                        tenant.platform_id().as_ref(),
                        tenant.company_id().as_ref(),
                        previous.dataset_id,
                        previous.id,
                        previous.updated_at_ms,
                        previous.content_hash,
                        body.name
                    ],
                )
                .map_err(sql_error)?;
            if changed != 1 {
                return Err(ApiError::bad_request("knowledge document changed before sync"));
            }
            tx.execute(
                "UPDATE knowledge_index_jobs SET import_hash=NULL
                WHERE platform_id=?1 AND company_id=?2 AND document_id=?3",
                params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), previous.id],
            )
            .map_err(sql_error)?;
            replace_document_chunks_tx(
                &tx,
                &tenant,
                &previous.dataset_id,
                &previous.id,
                &body.name,
                &body.metadata,
                true,
                chunks,
                now,
            )?;
            tx.commit().map_err(sql_error)
        })
        .await
    }

    pub async fn enqueue_import(
        &self,
        dataset_id: String,
        body: KnowledgeDocumentImportRequest,
    ) -> Result<KnowledgeDocumentImportQueuedResponse, ApiError> {
        validate_import_enqueue_request(&body)?;
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            enqueue_import_blocking(path, &tenant, &dataset_id, body)
        })
        .await
    }

    pub async fn get_index_job(&self, job_id: String) -> Result<KnowledgeIndexJobDto, ApiError> {
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            get_index_job_blocking(path, &tenant, &job_id)
        })
        .await
    }

    pub async fn process_next_index_job(&self) -> Result<Option<KnowledgeIndexJobDto>, ApiError> {
        let database = self.database.clone();
        let tenant = self.tenant.clone();
        let Some(claimed) =
            spawn_store_task(database.clone(), tenant.clone(), claim_next_index_job_blocking)
                .await?
        else {
            return Ok(None);
        };

        let result = self.prepare_claimed_index_job(&claimed).await;
        match result {
            Ok((body, chunks)) => {
                match spawn_store_task(database.clone(), tenant.clone(), {
                    let claimed = claimed.clone();
                    move |path, tenant| {
                        complete_index_job_blocking(path, &tenant, claimed, body, chunks)
                    }
                })
                .await
                {
                    Ok(job) => Ok(Some(job)),
                    Err(error) => {
                        let message = error.to_string();
                        let job = spawn_store_task(database, tenant, move |path, tenant| {
                            retry_or_fail_index_job_blocking(
                                path,
                                &tenant,
                                &claimed.id,
                                &claimed.document_id,
                                claimed.attempt_count,
                                &message,
                            )
                        })
                        .await?;
                        Ok(Some(job))
                    }
                }
            }
            Err(error) => {
                let message = error.to_string();
                let job = spawn_store_task(database, tenant, move |path, tenant| {
                    retry_or_fail_index_job_blocking(
                        path,
                        &tenant,
                        &claimed.id,
                        &claimed.document_id,
                        claimed.attempt_count,
                        &message,
                    )
                })
                .await?;
                Ok(Some(job))
            }
        }
    }

    pub async fn reindex_document(
        &self,
        document_id: String,
    ) -> Result<KnowledgeDocumentDto, ApiError> {
        let database = self.database.clone();
        let tenant = self.tenant.clone();
        let load_document_id = document_id.clone();
        let reindex = spawn_store_task(database.clone(), tenant.clone(), move |path, tenant| {
            load_document_for_reindex_blocking(path, &tenant, &load_document_id)
        })
        .await?;
        let prepared_chunks = match self
            .prepare_index_chunks(&reindex.dataset, &reindex.document.body)
            .await
        {
            Ok(chunks) => chunks,
            Err(error) => {
                let message = error.to_string();
                let fail_document_id = reindex.document.id.clone();
                let _ = spawn_store_task(database.clone(), tenant.clone(), move |path, tenant| {
                    mark_document_failed_blocking(path, &tenant, &fail_document_id, &message)
                })
                .await;
                return Err(error);
            }
        };

        spawn_store_task(database, tenant, move |path, tenant| {
            reindex_document_blocking(path, &tenant, &reindex.document.id, prepared_chunks)
        })
        .await
    }

    pub async fn delete_document(
        &self,
        document_id: String,
    ) -> Result<KnowledgeDocumentDto, ApiError> {
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            delete_document_blocking(path, &tenant, &document_id)
        })
        .await
    }

    pub async fn update_document(
        &self,
        document_id: String,
        body: KnowledgeDocumentPatchRequest,
    ) -> Result<KnowledgeDocumentDto, ApiError> {
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            update_document_blocking(path, &tenant, &document_id, body)
        })
        .await
    }

    pub async fn batch_update_documents(
        &self,
        body: KnowledgeDocumentsBatchActionRequest,
    ) -> Result<Vec<KnowledgeDocumentDto>, ApiError> {
        let database = self.database.clone();
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            batch_update_documents_blocking(path, &tenant, body)
        })
        .await
    }

    pub(crate) async fn load_chat_chunk(
        &self,
        selected: Vec<String>,
        dataset_id: String,
        document_id: String,
        chunk_id: String,
    ) -> Result<(String, String), ApiError> {
        validate_id(&document_id, "document_id")?;
        validate_id(&chunk_id, "chunk_id")?;
        spawn_store_task(self.database.clone(), self.tenant.clone(), move |database, tenant| {
            resolve_retrieval_scope_blocking(database.clone(), &tenant, &selected)?;
            const SQL: &str = "SELECT c.title, c.content FROM knowledge_chunks c
                JOIN knowledge_documents d ON d.platform_id = c.platform_id
                    AND d.company_id = c.company_id AND d.dataset_id = c.dataset_id
                    AND d.id = c.document_id
                WHERE c.platform_id = $1 AND c.company_id = $2 AND c.dataset_id = $3
                    AND c.document_id = $4 AND c.id = $5 AND c.enabled AND d.enabled
                    AND d.status = 'completed'";
            let row = if database.provider() == DatabaseProvider::Postgres {
                database
                    .connect_postgres()
                    .map_err(database_error)?
                    .query_opt(
                        SQL,
                        &[
                            &tenant.platform_id().as_ref(),
                            &tenant.company_id().as_ref(),
                            &dataset_id,
                            &document_id,
                            &chunk_id,
                        ],
                    )
                    .map_err(|error| database_error(error.into()))?
                    .map(|row| (row.get(0), row.get(1)))
            } else {
                database
                    .connect()
                    .map_err(database_error)?
                    .query_row(
                        SQL,
                        params![
                            tenant.platform_id().as_ref(),
                            tenant.company_id().as_ref(),
                            dataset_id,
                            document_id,
                            chunk_id
                        ],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()
                    .map_err(sql_error)?
            };
            row.ok_or_else(|| ApiError::not_found("knowledge chunk not found"))
        })
        .await
    }

    pub async fn retrieve(
        &self,
        request: KnowledgeRetrieveRequest,
    ) -> Result<KnowledgeRetrieveResponse, ApiError> {
        validate_retrieve_request(&request)?;
        let mut scope = {
            let database = self.database.clone();
            let dataset_ids = request.dataset_ids.clone();
            spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
                resolve_retrieval_scope_blocking(path, &tenant, &dataset_ids)
            })
            .await?
        };
        let mut queries = Vec::new();
        for (model, ids) in std::mem::take(&mut scope.vector_datasets) {
            let store = self.for_model(model.as_deref()).await?;
            if store.embedder.dimensions() == 0 {
                return Err(ApiError::not_implemented(
                    "knowledge retrieval requires an embedding provider for vector or hybrid datasets",
                ));
            }
            if let Some(vector) = store.get_or_compute_embedding(&request.query).await? {
                queries.push((ids, vector));
            }
        }
        let database = self.database.clone();
        let vector_weight = self.vector_weight;
        let keyword_weight = self.keyword_weight;
        spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            retrieve_blocking(
                path,
                &tenant,
                request,
                scope,
                queries,
                vector_weight,
                keyword_weight,
            )
        })
        .await
    }

    async fn get_or_compute_embedding(&self, text: &str) -> Result<Option<Vec<f32>>, ApiError> {
        if self.embedder.dimensions() == 0 {
            return Ok(None);
        }

        let mut bytes = self.embedding_batch(&[text]).await?;
        Ok(bytes.pop().map(|v| vector::bytes_to_vec(&v)))
    }

    async fn embedding_batch(&self, texts: &[&str]) -> Result<Vec<Vec<u8>>, ApiError> {
        let hashes: Vec<_> = texts
            .iter()
            .map(|text| {
                content_hash(&format!(
                    "{:?}:{}:{}:{text}",
                    self.embedding_model,
                    self.embedder.name(),
                    self.embedder.dimensions()
                ))
            })
            .collect();
        let keys = hashes.clone();
        let mut found = spawn_store_task(
            self.database.clone(),
            self.tenant.clone(),
            move |database, tenant| read_cached_vectors(database, &tenant, &keys),
        )
        .await?;
        let mut missing = Vec::new();
        let mut inputs = Vec::new();
        for (key, text) in hashes.iter().zip(texts) {
            if !found.contains_key(key) && !missing.contains(key) {
                missing.push(key.clone());
                inputs.push(*text);
            }
        }
        if !inputs.is_empty() {
            self.wait_for_embedding_request_slot().await;
            let vectors = self
                .embedder
                .embed(&inputs)
                .await
                .map_err(|_| ApiError::bad_request("knowledge embedding failed"))?;
            if vectors.len() != inputs.len()
                || vectors.iter().any(|v| {
                    v.is_empty() || v.len() != vectors[0].len() || v.iter().any(|x| !x.is_finite())
                })
            {
                return Err(ApiError::bad_request("invalid knowledge embedding batch"));
            }
            let updates: Vec<_> =
                missing.into_iter().zip(vectors.iter().map(|v| vector::vec_to_bytes(v))).collect();
            found.extend(updates.iter().cloned());
            let size = self.embedding_cache_size;
            spawn_store_task(
                self.database.clone(),
                self.tenant.clone(),
                move |database, tenant| write_cached_vectors(database, &tenant, updates, size),
            )
            .await?;
        }
        hashes
            .iter()
            .map(|key| {
                found
                    .get(key)
                    .cloned()
                    .ok_or_else(|| ApiError::internal("missing knowledge embedding"))
            })
            .collect()
    }

    async fn wait_for_embedding_request_slot(&self) {
        if self.embedding_request_interval.is_zero() {
            return;
        }

        let mut last_request_at = self.last_embedding_request_at.lock().await;
        if let Some(previous) = *last_request_at {
            let elapsed = previous.elapsed();
            if elapsed < self.embedding_request_interval {
                tokio::time::sleep(self.embedding_request_interval - elapsed).await;
            }
        }
        *last_request_at = Some(Instant::now());
    }

    async fn prepare_claimed_index_job(
        &self,
        job: &ClaimedIndexJob,
    ) -> Result<(KnowledgeDocumentCreateRequest, Vec<PreparedKnowledgeChunk>), ApiError> {
        if job.payload_kind != "import" {
            return Err(ApiError::bad_request(format!(
                "unsupported knowledge index payload kind: {}",
                job.payload_kind
            )));
        }
        let import: KnowledgeDocumentImportRequest = serde_json::from_str(&job.payload_json)
            .map_err(|error| {
                ApiError::bad_request(format!("knowledge index job payload is invalid: {error}"))
            })?;
        let parsed =
            tokio::task::spawn_blocking(move || crate::import::parse_document_import(import))
                .await
                .map_err(|_| ApiError::internal("knowledge import parser failed"))??;
        let dataset_id = job.dataset_id.clone();
        let database = self.database.clone();
        let dataset = spawn_store_task(database, self.tenant.clone(), move |path, tenant| {
            get_dataset_blocking(path, &tenant, &dataset_id)
        })
        .await?;
        let chunks = self.prepare_index_chunks(&dataset, &parsed.create).await?;
        Ok((parsed.create, chunks))
    }

    async fn prepare_index_chunks(
        &self,
        dataset: &KnowledgeDatasetDto,
        body: &KnowledgeDocumentCreateRequest,
    ) -> Result<Vec<PreparedKnowledgeChunk>, ApiError> {
        let chunks = prepare_chunks_for_dataset(dataset, body)?;
        if chunks.is_empty() {
            return Err(ApiError::bad_request(
                "document has no indexable text chunks; check that the file is not empty and PDF text is extractable",
            ));
        }
        let needs_embedding = dataset_needs_embedding(dataset);
        let store = if needs_embedding {
            self.for_model(dataset.embedding_model.as_deref()).await?
        } else {
            self.clone()
        };
        if needs_embedding && store.embedder.dimensions() == 0 {
            return Err(ApiError::not_implemented(
                "knowledge dataset requires an embedding provider",
            ));
        }

        let mut chunks = chunks;
        if needs_embedding {
            for batch in chunks.chunks_mut(8) {
                let texts: Vec<_> =
                    batch.iter().filter(|c| c.indexed).map(|c| c.index_content.as_str()).collect();
                if texts.is_empty() {
                    continue;
                }
                let vectors = store.embedding_batch(&texts).await?;
                for (chunk, bytes) in batch.iter_mut().filter(|c| c.indexed).zip(vectors) {
                    chunk.embedding = Some(bytes);
                }
            }
        }
        Ok(chunks)
    }
}

async fn spawn_store_task<T: Send + 'static>(
    database: GlobalDatabase,
    tenant: TenantScope,
    task: impl FnOnce(GlobalDatabase, TenantScope) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(move || task(database, tenant))
        .await
        .map_err(|error| ApiError::internal(format!("knowledge store task failed: {error}")))?
}

fn list_datasets_blocking(
    database: GlobalDatabase,
    tenant: TenantScope,
) -> Result<Vec<KnowledgeDatasetDto>, ApiError> {
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.list_datasets(&tenant))
            .map_err(database_error);
    }
    let conn = database.connect().map_err(database_error)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, name, description, chunking_mode, indexing_mode, retrieval_mode, \
             keyword_count, top_k, score_threshold_enabled, score_threshold, rerank_enabled, \
             embedding_model, rerank_model, created_at_ms, updated_at_ms FROM knowledge_datasets \
             WHERE platform_id = ?1 AND company_id = ?2 \
             ORDER BY updated_at_ms DESC, name ASC",
        )
        .map_err(sql_error)?;
    let rows = stmt
        .query_map(params![tenant.platform_id().as_ref(), tenant.company_id().as_ref()], |row| {
            dataset_from_row(&conn, &tenant, row)
        })
        .map_err(sql_error)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sql_error)
}

fn get_dataset_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    dataset_id: &str,
) -> Result<KnowledgeDatasetDto, ApiError> {
    validate_id(dataset_id, "dataset_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.get_dataset(tenant, dataset_id))
            .map_err(database_error)?
            .ok_or_else(|| {
                ApiError::not_found(format!("knowledge dataset not found: {dataset_id}"))
            });
    }
    let conn = database.connect().map_err(database_error)?;
    query_dataset(&conn, tenant, dataset_id)?
        .ok_or_else(|| ApiError::not_found(format!("knowledge dataset not found: {dataset_id}")))
}

fn create_dataset_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    body: KnowledgeDatasetCreateRequest,
) -> Result<KnowledgeDatasetDto, ApiError> {
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.create_dataset(tenant, body))
            .map_err(database_error);
    }
    let conn = database.connect().map_err(database_error)?;
    let id = Uuid::new_v4().to_string();
    let now = now_ms();
    conn.execute(
        "INSERT INTO knowledge_datasets \
         (platform_id, company_id, id, name, description, chunking_mode, indexing_mode, retrieval_mode, keyword_count, \
          top_k, score_threshold_enabled, score_threshold, rerank_enabled, embedding_model, \
          rerank_model, created_at_ms, updated_at_ms) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        params![
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            id,
            body.name.trim(),
            body.description.trim(),
            chunking_mode_as_str(&body.chunking_mode),
            indexing_mode_as_str(&body.indexing_mode),
            retrieval_mode_as_str(&body.retrieval_mode),
            i64::try_from(body.keyword_count).unwrap_or(i64::MAX),
            i64::try_from(body.top_k.clamp(1, MAX_TOP_K)).unwrap_or(i64::MAX),
            bool_to_i64(body.score_threshold_enabled),
            body.score_threshold,
            bool_to_i64(body.rerank_enabled),
            body.embedding_model.as_deref(),
            body.rerank_model.as_deref(),
            now,
            now,
        ],
    )
    .map_err(sql_error)?;

    query_dataset(&conn, tenant, &id)?
        .ok_or_else(|| ApiError::internal("knowledge dataset was not saved"))
}

fn delete_dataset_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    dataset_id: &str,
) -> Result<KnowledgeDatasetDto, ApiError> {
    validate_id(dataset_id, "dataset_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.delete_dataset(tenant, dataset_id))
            .map_err(database_error)?
            .ok_or_else(|| {
                ApiError::not_found(format!("knowledge dataset not found: {dataset_id}"))
            });
    }
    let conn = database.connect().map_err(database_error)?;
    let dataset = query_dataset(&conn, tenant, dataset_id)?
        .ok_or_else(|| ApiError::not_found(format!("knowledge dataset not found: {dataset_id}")))?;
    let scope = params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), dataset_id];
    conn.execute(
        "DELETE FROM knowledge_chunks_fts \
         WHERE platform_id = ?1 AND company_id = ?2 AND dataset_id = ?3",
        scope,
    )
    .map_err(sql_error)?;
    conn.execute(
        "DELETE FROM knowledge_chunks \
         WHERE platform_id = ?1 AND company_id = ?2 AND dataset_id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), dataset_id],
    )
    .map_err(sql_error)?;
    conn.execute(
        "DELETE FROM knowledge_documents \
         WHERE platform_id = ?1 AND company_id = ?2 AND dataset_id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), dataset_id],
    )
    .map_err(sql_error)?;
    conn.execute(
        "DELETE FROM knowledge_datasets \
         WHERE platform_id = ?1 AND company_id = ?2 AND id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), dataset_id],
    )
    .map_err(sql_error)?;
    Ok(dataset)
}

fn list_documents_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    dataset_id: &str,
) -> Result<Vec<KnowledgeDocumentDto>, ApiError> {
    list_documents_with_query_blocking(
        database,
        tenant,
        dataset_id,
        &KnowledgeDocumentListQuery::default(),
    )
}

fn list_documents_with_query_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    dataset_id: &str,
    query: &KnowledgeDocumentListQuery,
) -> Result<Vec<KnowledgeDocumentDto>, ApiError> {
    validate_id(dataset_id, "dataset_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.list_documents(tenant, dataset_id, query))
            .map_err(database_error);
    }
    let conn = database.connect().map_err(database_error)?;
    ensure_dataset_exists(&conn, tenant, dataset_id)?;
    if let Some(status) = query.status.as_ref() {
        let status_value = document_status_as_str(status);
        let mut stmt = conn
            .prepare(
                "SELECT id, dataset_id, name, metadata_json, enabled, created_at_ms, updated_at_ms, \
                 status, error_message, content_hash, char_count, recall_count, archived_at_ms \
                 FROM knowledge_documents WHERE platform_id = ?1 AND company_id = ?2 \
                 AND dataset_id = ?3 AND status = ?4 \
                 ORDER BY updated_at_ms DESC, name ASC",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map(
                params![
                    tenant.platform_id().as_ref(),
                    tenant.company_id().as_ref(),
                    dataset_id,
                    status_value,
                ],
                |row| document_from_row(&conn, tenant, row),
            )
            .map_err(sql_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sql_error)
    } else {
        let mut stmt = conn
            .prepare(
                "SELECT id, dataset_id, name, metadata_json, enabled, created_at_ms, updated_at_ms, \
                 status, error_message, content_hash, char_count, recall_count, archived_at_ms \
                 FROM knowledge_documents WHERE platform_id = ?1 AND company_id = ?2 \
                 AND dataset_id = ?3 ORDER BY updated_at_ms DESC, name ASC",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map(
                params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), dataset_id],
                |row| document_from_row(&conn, tenant, row),
            )
            .map_err(sql_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sql_error)
    }
}

fn list_chunks_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    document_id: &str,
) -> Result<Vec<KnowledgeChunkDto>, ApiError> {
    validate_id(document_id, "document_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.list_chunks(tenant, document_id))
            .map_err(database_error)?
            .ok_or_else(|| {
                ApiError::not_found(format!("knowledge document not found: {document_id}"))
            });
    }
    let conn = database.connect().map_err(database_error)?;
    if query_document(&conn, tenant, document_id)?.is_none() {
        return Err(ApiError::not_found(format!("knowledge document not found: {document_id}")));
    }
    let mut stmt = conn
        .prepare(
            "SELECT id, dataset_id, document_id, title, content, metadata_json, ordinal, chunk_type, \
             start_at, end_at, parent_chunk_id, prev_chunk_id, next_chunk_id, context_header \
             FROM knowledge_chunks WHERE platform_id = ?1 AND company_id = ?2 \
             AND document_id = ?3 ORDER BY ordinal ASC, id ASC",
        )
        .map_err(sql_error)?;
    let rows = stmt
        .query_map(
            params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
            |row| chunk_from_row(row, None, KnowledgeMatchType::FullText),
        )
        .map_err(sql_error)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sql_error)
}

fn prepare_chunks_for_dataset(
    dataset: &KnowledgeDatasetDto,
    body: &KnowledgeDocumentCreateRequest,
) -> Result<Vec<PreparedKnowledgeChunk>, ApiError> {
    match dataset.chunking_mode {
        KnowledgeChunkingMode::General => Ok(chunk_text(&body.content)
            .into_iter()
            .map(|chunk| PreparedKnowledgeChunk {
                ordinal: chunk.ordinal,
                title: body.name.trim().to_string(),
                index_content: chunk.embedding_content(),
                content: chunk.content,
                metadata: json!({ "chunking_mode": "general" }),
                chunk_type: KnowledgeChunkType::Text,
                start_at: chunk.start_at,
                end_at: chunk.end_at,
                parent_position: None,
                context_header: chunk.context_header,
                indexed: true,
                embedding: None,
            })
            .collect()),
        KnowledgeChunkingMode::ParentChild => Ok(prepare_parent_child_chunks(body)),
        KnowledgeChunkingMode::Qa => prepare_qa_chunks(body),
    }
}

fn prepare_parent_child_chunks(
    body: &KnowledgeDocumentCreateRequest,
) -> Vec<PreparedKnowledgeChunk> {
    let parents = chunk_text_with_limits(&body.content, 1600, 120);
    let mut chunks = Vec::new();
    for parent in parents {
        let parent_position = chunks.len();
        chunks.push(PreparedKnowledgeChunk {
            ordinal: parent_position,
            title: format!("{} · {}", body.name.trim(), parent.ordinal + 1),
            content: parent.content.clone(),
            index_content: parent.embedding_content(),
            metadata: json!({
                "chunking_mode": "parent_child",
                "parent_index": parent.ordinal,
            }),
            chunk_type: KnowledgeChunkType::ParentText,
            start_at: parent.start_at,
            end_at: parent.end_at,
            parent_position: None,
            context_header: parent.context_header.clone(),
            indexed: false,
            embedding: None,
        });
        let children = chunk_text_with_limits(&parent.content, 360, 40);
        for child in children {
            let context_header = if child.context_header.is_empty() {
                parent.context_header.clone()
            } else {
                child.context_header.clone()
            };
            let index_content = if context_header.is_empty() {
                child.content.trim().to_string()
            } else {
                format!("{}\n\n{}", context_header, child.content.trim())
            };
            chunks.push(PreparedKnowledgeChunk {
                ordinal: chunks.len(),
                title: format!(
                    "{} · {}.{}",
                    body.name.trim(),
                    parent.ordinal + 1,
                    child.ordinal + 1
                ),
                content: child.content.clone(),
                index_content,
                metadata: json!({
                    "chunking_mode": "parent_child",
                    "parent_index": parent.ordinal,
                    "child_index": child.ordinal,
                    "child_content": child.content,
                }),
                chunk_type: KnowledgeChunkType::Text,
                start_at: parent.start_at + child.start_at,
                end_at: parent.start_at + child.end_at,
                parent_position: Some(parent_position),
                context_header,
                indexed: true,
                embedding: None,
            });
        }
    }
    chunks
}

fn prepare_qa_chunks(
    body: &KnowledgeDocumentCreateRequest,
) -> Result<Vec<PreparedKnowledgeChunk>, ApiError> {
    let pairs = parse_qa_pairs(&body.content);
    if pairs.is_empty() {
        return Err(ApiError::bad_request(
            "Q&A knowledge document must contain question and answer pairs",
        ));
    }
    Ok(pairs
        .into_iter()
        .enumerate()
        .map(|(index, (question, answer))| PreparedKnowledgeChunk {
            ordinal: index,
            title: question.clone(),
            index_content: question.clone(),
            content: answer.clone(),
            metadata: json!({
                "chunking_mode": "qa",
                "question": question,
                "answer": answer,
            }),
            chunk_type: KnowledgeChunkType::Qa,
            start_at: 0,
            end_at: 0,
            parent_position: None,
            context_header: String::new(),
            indexed: true,
            embedding: None,
        })
        .collect())
}

fn parse_qa_pairs(content: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    let mut question = String::new();
    let mut answer = String::new();
    let mut answer_started = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(value) = strip_question_prefix(line) {
            push_qa_pair(&mut pairs, &mut question, &mut answer);
            question = value.to_string();
            answer_started = false;
            continue;
        }
        if let Some(value) = strip_answer_prefix(line) {
            if !question.is_empty() {
                push_joined_line(&mut answer, value);
                answer_started = true;
            }
            continue;
        }
        if !question.is_empty() {
            push_joined_line(&mut answer, line);
            answer_started = true;
        }
    }
    if answer_started {
        push_qa_pair(&mut pairs, &mut question, &mut answer);
    }

    if pairs.is_empty() { parse_paragraph_qa_pairs(content) } else { pairs }
}

fn parse_paragraph_qa_pairs(content: &str) -> Vec<(String, String)> {
    content
        .split("\n\n")
        .filter_map(|block| {
            let lines =
                block.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>();
            if lines.len() < 2 {
                return None;
            }
            let question = lines[0].to_string();
            let answer = lines[1..].join("\n");
            (!question.is_empty() && !answer.trim().is_empty()).then_some((question, answer))
        })
        .collect()
}

fn strip_question_prefix(line: &str) -> Option<&str> {
    strip_prefixed_line(
        line,
        &[
            "Q:",
            "Q：",
            "q:",
            "q：",
            "Question:",
            "Question：",
            "question:",
            "question：",
            "问题:",
            "问题：",
            "问:",
            "问：",
        ],
    )
}

fn strip_answer_prefix(line: &str) -> Option<&str> {
    strip_prefixed_line(
        line,
        &[
            "A:",
            "A：",
            "a:",
            "a：",
            "Answer:",
            "Answer：",
            "answer:",
            "answer：",
            "答案:",
            "答案：",
            "答:",
            "答：",
        ],
    )
}

fn strip_prefixed_line<'a>(line: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    for prefix in prefixes {
        if let Some(value) = line.strip_prefix(prefix) {
            return Some(value.trim());
        }
    }
    None
}

fn push_qa_pair(pairs: &mut Vec<(String, String)>, question: &mut String, answer: &mut String) {
    let question_value = question.trim();
    let answer_value = answer.trim();
    if !question_value.is_empty() && !answer_value.is_empty() {
        pairs.push((question_value.to_string(), answer_value.to_string()));
    }
    question.clear();
    answer.clear();
}

fn push_joined_line(target: &mut String, line: &str) {
    if !target.is_empty() {
        target.push('\n');
    }
    target.push_str(line);
}

fn create_document_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    dataset_id: &str,
    body: KnowledgeDocumentCreateRequest,
    chunks: Vec<PreparedKnowledgeChunk>,
) -> Result<KnowledgeDocumentDto, ApiError> {
    validate_id(dataset_id, "dataset_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.create_document_with_chunks(tenant, dataset_id, body, chunks))
            .map_err(database_error);
    }
    let mut conn = database.connect().map_err(database_error)?;
    ensure_dataset_exists(&conn, tenant, dataset_id)?;

    let document_id = Uuid::new_v4().to_string();
    let now = now_ms();
    let document_hash = content_hash(&body.content);
    let char_count = unicode_char_count(&body.content);
    let metadata_json = serde_json::to_string(&metadata_or_object(body.metadata.clone()))
        .map_err(|error| ApiError::bad_request(format!("document metadata is invalid: {error}")))?;
    let tx = conn.transaction().map_err(sql_error)?;
    tx.execute(
        "INSERT INTO knowledge_documents \
         (platform_id, company_id, id, dataset_id, name, content, metadata_json, enabled, status, error_message, \
          content_hash, char_count, recall_count, archived_at_ms, created_at_ms, updated_at_ms) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, '', ?10, ?11, 0, NULL, ?12, ?13)",
        params![
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            document_id,
            dataset_id,
            body.name.trim(),
            body.content,
            metadata_json,
            bool_to_i64(body.enabled),
            document_status_as_str(&KnowledgeDocumentStatus::Processing),
            document_hash,
            i64::try_from(char_count).unwrap_or(i64::MAX),
            now,
            now,
        ],
    )
    .map_err(sql_error)?;
    replace_document_chunks_tx(
        &tx,
        tenant,
        dataset_id,
        &document_id,
        body.name.trim(),
        &body.metadata,
        body.enabled,
        chunks,
        now,
    )?;
    tx.execute(
        "UPDATE knowledge_documents \
         SET status = ?1, error_message = '', archived_at_ms = NULL, updated_at_ms = ?2 \
         WHERE platform_id = ?3 AND company_id = ?4 AND id = ?5",
        params![
            final_document_status(body.enabled),
            now,
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            document_id,
        ],
    )
    .map_err(sql_error)?;
    tx.commit().map_err(sql_error)?;

    query_document(&conn, tenant, &document_id)?
        .ok_or_else(|| ApiError::internal("knowledge document was not saved"))
}

fn enqueue_import_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    dataset_id: &str,
    body: KnowledgeDocumentImportRequest,
) -> Result<KnowledgeDocumentImportQueuedResponse, ApiError> {
    validate_id(dataset_id, "dataset_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.enqueue_import(tenant, dataset_id, body))
            .map_err(database_error);
    }
    let mut conn = database.connect().map_err(database_error)?;
    ensure_dataset_exists(&conn, tenant, dataset_id)?;

    let filename = clean_import_filename(&body.filename)?;
    let mime_type = normalize_import_mime(body.mime_type.as_deref())
        .or_else(|| mime_guess::from_path(&filename).first_raw().map(str::to_string));
    let source_bytes = import_source_bytes(&body.content_base64)?;
    let metadata_json = serde_json::to_string(&metadata_or_object(body.metadata.clone()))
        .map_err(|error| ApiError::bad_request(format!("document metadata is invalid: {error}")))?;
    let payload_json = serde_json::to_string(&body).map_err(|error| {
        ApiError::bad_request(format!("knowledge import payload is invalid: {error}"))
    })?;
    let document_id = Uuid::new_v4().to_string();
    let job_id = Uuid::new_v4().to_string();
    let now = now_ms();

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(sql_error)?;
    let fingerprint = content_hash(&payload_json);
    let existing = tx
        .query_row(
            "SELECT j.document_id, j.id FROM knowledge_index_jobs j JOIN knowledge_documents
             d ON j.platform_id=d.platform_id AND j.company_id=d.company_id AND
             j.document_id=d.id AND j.dataset_id=d.dataset_id WHERE j.platform_id=?1 AND
             j.company_id=?2 AND j.dataset_id=?3 AND j.import_hash=?4 AND j.status IN
             ('queued', 'processing', 'completed') AND d.status IN ('pending', 'processing',
             'completed') AND d.name=?5 AND d.enabled=?6 LIMIT 1",
            params![
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                dataset_id,
                fingerprint,
                filename,
                body.enabled
            ],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(sql_error)?;
    let (document_id, job_id) = if let Some(pair) = existing {
        pair
    } else {
        tx.execute(
        "INSERT INTO knowledge_documents \
         (platform_id, company_id, id, dataset_id, name, content, metadata_json, enabled, status, error_message, \
          content_hash, char_count, recall_count, archived_at_ms, created_at_ms, updated_at_ms) \
         VALUES (?1, ?2, ?3, ?4, ?5, '', ?6, ?7, ?8, '', '', 0, 0, NULL, ?9, ?10)",
        params![
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            document_id,
            dataset_id,
            filename,
            metadata_json,
            bool_to_i64(body.enabled),
            document_status_as_str(&KnowledgeDocumentStatus::Pending),
            now,
            now,
        ],
    )
    .map_err(sql_error)?;
    tx.execute(
        "INSERT INTO knowledge_index_jobs \
         (platform_id, company_id, id, dataset_id, document_id, status, error_message, payload_kind, payload_json, import_hash, \
          created_at_ms, updated_at_ms, started_at_ms, finished_at_ms) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, '', 'import', ?7, ?10, ?8, ?9, NULL, NULL)",
        params![
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            job_id,
            dataset_id,
            document_id,
            index_job_status_as_str(&KnowledgeIndexJobStatus::Queued),
            payload_json,
            now,
            now,
            fingerprint,
        ],
    )
    .map_err(sql_error)?;
        (document_id, job_id)
    };
    tx.commit().map_err(sql_error)?;

    let document = query_document(&conn, tenant, &document_id)?
        .ok_or_else(|| ApiError::internal("queued knowledge document was not saved"))?;
    let job = query_index_job(&conn, tenant, &job_id)?
        .ok_or_else(|| ApiError::internal("knowledge index job was not saved"))?;
    Ok(KnowledgeDocumentImportQueuedResponse {
        document,
        job,
        filename,
        mime_type,
        source_bytes,
        warnings: Vec::new(),
    })
}

fn get_index_job_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    job_id: &str,
) -> Result<KnowledgeIndexJobDto, ApiError> {
    validate_id(job_id, "job_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.get_index_job(tenant, job_id))
            .map_err(database_error)?
            .ok_or_else(|| {
                ApiError::not_found(format!("knowledge index job not found: {job_id}"))
            });
    }
    let conn = database.connect().map_err(database_error)?;
    query_index_job(&conn, tenant, job_id)?
        .ok_or_else(|| ApiError::not_found(format!("knowledge index job not found: {job_id}")))
}

fn claim_next_index_job_blocking(
    database: GlobalDatabase,
    tenant: TenantScope,
) -> Result<Option<ClaimedIndexJob>, ApiError> {
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.claim_next_index_job(&tenant))
            .map_err(database_error);
    }
    let mut conn = database.connect().map_err(database_error)?;
    let now = now_ms();
    let stale_started_before = now.saturating_sub(INDEX_JOB_LEASE_TIMEOUT_MS);
    let lease_expires_at_ms = now.saturating_add(INDEX_JOB_LEASE_TIMEOUT_MS);
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(sql_error)?;
    fail_expired_index_jobs_tx(&tx, &tenant, now, stale_started_before)?;
    let claimed = tx
        .query_row(
            "SELECT id, dataset_id, document_id, payload_kind, payload_json, attempt_count + 1 \
             FROM knowledge_index_jobs \
             WHERE platform_id = ?1 AND company_id = ?2 AND ( \
                (status = ?3 AND retry_after_ms <= ?4) \
                OR (status = ?5 \
                    AND ((lease_expires_at_ms > 0 AND lease_expires_at_ms <= ?4) \
                         OR (lease_expires_at_ms = 0 AND started_at_ms IS NOT NULL \
                             AND started_at_ms <= ?6)) \
                    AND attempt_count < ?7)) \
             ORDER BY CASE WHEN status = ?5 THEN 0 ELSE 1 END, retry_after_ms ASC, \
                      created_at_ms ASC, id ASC LIMIT 1",
            params![
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                index_job_status_as_str(&KnowledgeIndexJobStatus::Queued),
                now,
                index_job_status_as_str(&KnowledgeIndexJobStatus::Processing),
                stale_started_before,
                INDEX_JOB_MAX_ATTEMPTS,
            ],
            |row| {
                Ok(ClaimedIndexJob {
                    id: row.get(0)?,
                    dataset_id: row.get(1)?,
                    document_id: row.get(2)?,
                    payload_kind: row.get(3)?,
                    payload_json: row.get(4)?,
                    attempt_count: row.get(5)?,
                })
            },
        )
        .optional()
        .map_err(sql_error)?;
    let Some(claimed) = claimed else {
        tx.commit().map_err(sql_error)?;
        return Ok(None);
    };
    let updated = tx
        .execute(
            "UPDATE knowledge_index_jobs \
             SET status = ?1, error_message = '', updated_at_ms = ?2, started_at_ms = ?3, \
                 finished_at_ms = NULL, attempt_count = attempt_count + 1, retry_after_ms = 0, \
                 lease_expires_at_ms = ?4 \
             WHERE platform_id = ?5 AND company_id = ?6 AND id = ?7 AND status IN (?8, ?9)",
            params![
                index_job_status_as_str(&KnowledgeIndexJobStatus::Processing),
                now,
                now,
                lease_expires_at_ms,
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                claimed.id,
                index_job_status_as_str(&KnowledgeIndexJobStatus::Queued),
                index_job_status_as_str(&KnowledgeIndexJobStatus::Processing),
            ],
        )
        .map_err(sql_error)?;
    if updated == 0 {
        tx.commit().map_err(sql_error)?;
        return Ok(None);
    }
    tx.execute(
        "UPDATE knowledge_documents SET status = ?1, error_message = '', updated_at_ms = ?2 \
         WHERE platform_id = ?3 AND company_id = ?4 AND id = ?5",
        params![
            document_status_as_str(&KnowledgeDocumentStatus::Processing),
            now,
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            claimed.document_id,
        ],
    )
    .map_err(sql_error)?;
    tx.commit().map_err(sql_error)?;
    Ok(Some(claimed))
}

fn fail_expired_index_jobs_tx(
    tx: &Transaction<'_>,
    tenant: &TenantScope,
    now: u64,
    stale_started_before: u64,
) -> Result<(), ApiError> {
    let expired = {
        let mut stmt = tx
            .prepare(
                "SELECT id, document_id FROM knowledge_index_jobs \
                 WHERE platform_id = ?1 AND company_id = ?2 AND status = ?3 \
                   AND ((lease_expires_at_ms > 0 AND lease_expires_at_ms <= ?4) \
                        OR (lease_expires_at_ms = 0 AND started_at_ms IS NOT NULL \
                            AND started_at_ms <= ?5)) \
                   AND attempt_count >= ?6",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map(
                params![
                    tenant.platform_id().as_ref(),
                    tenant.company_id().as_ref(),
                    index_job_status_as_str(&KnowledgeIndexJobStatus::Processing),
                    now,
                    stale_started_before,
                    INDEX_JOB_MAX_ATTEMPTS,
                ],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .map_err(sql_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sql_error)?
    };

    for (job_id, document_id) in expired {
        mark_index_job_failed_tx(
            tx,
            tenant,
            &job_id,
            &document_id,
            &index_job_timed_out_message(),
            now,
        )?;
    }
    Ok(())
}

fn complete_index_job_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    job: ClaimedIndexJob,
    body: KnowledgeDocumentCreateRequest,
    chunks: Vec<PreparedKnowledgeChunk>,
) -> Result<KnowledgeIndexJobDto, ApiError> {
    validate_id(&job.id, "job_id")?;
    validate_id(&job.document_id, "document_id")?;
    validate_id(&job.dataset_id, "dataset_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.complete_index_job(tenant, job, body, chunks))
            .map_err(database_error);
    }
    let mut conn = database.connect().map_err(database_error)?;
    let now = now_ms();
    let metadata_json = serde_json::to_string(&metadata_or_object(body.metadata.clone()))
        .map_err(|error| ApiError::bad_request(format!("document metadata is invalid: {error}")))?;
    let document_hash = content_hash(&body.content);
    let char_count = unicode_char_count(&body.content);
    let result = (|| {
        let tx = conn.transaction().map_err(sql_error)?;
        replace_document_chunks_tx(
            &tx,
            tenant,
            &job.dataset_id,
            &job.document_id,
            body.name.trim(),
            &body.metadata,
            body.enabled,
            chunks,
            now,
        )?;
        tx.execute(
            "UPDATE knowledge_documents \
             SET name = ?1, content = ?2, metadata_json = ?3, enabled = ?4, status = ?5, \
                 error_message = '', content_hash = ?6, char_count = ?7, archived_at_ms = NULL, \
                 updated_at_ms = ?8 WHERE platform_id = ?9 AND company_id = ?10 AND id = ?11",
            params![
                body.name.trim(),
                body.content,
                metadata_json,
                bool_to_i64(body.enabled),
                final_document_status(body.enabled),
                document_hash,
                i64::try_from(char_count).unwrap_or(i64::MAX),
                now,
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                job.document_id,
            ],
        )
        .map_err(sql_error)?;
        tx.execute(
            "UPDATE knowledge_index_jobs \
                 SET status = ?1, error_message = '', payload_json = '', updated_at_ms = ?2, \
                 retry_after_ms = 0, lease_expires_at_ms = 0, finished_at_ms = ?3 \
                 WHERE platform_id = ?4 AND company_id = ?5 AND id = ?6",
            params![
                index_job_status_as_str(&KnowledgeIndexJobStatus::Completed),
                now,
                now,
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                job.id,
            ],
        )
        .map_err(sql_error)?;
        tx.commit().map_err(sql_error)
    })();
    result?;

    query_index_job(&conn, tenant, &job.id)?
        .ok_or_else(|| ApiError::not_found(format!("knowledge index job not found: {}", job.id)))
}

fn fail_index_job_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    job_id: &str,
    document_id: &str,
    error_message: &str,
) -> Result<KnowledgeIndexJobDto, ApiError> {
    validate_id(job_id, "job_id")?;
    validate_id(document_id, "document_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| {
                store.retry_or_fail_index_job(
                    tenant,
                    job_id,
                    document_id,
                    INDEX_JOB_MAX_ATTEMPTS,
                    error_message,
                )
            })
            .map_err(database_error);
    }
    let mut conn = database.connect().map_err(database_error)?;
    let now = now_ms();
    let tx = conn.transaction().map_err(sql_error)?;
    mark_index_job_failed_tx(&tx, tenant, job_id, document_id, error_message, now)?;
    tx.commit().map_err(sql_error)?;

    query_index_job(&conn, tenant, job_id)?
        .ok_or_else(|| ApiError::not_found(format!("knowledge index job not found: {job_id}")))
}

fn retry_or_fail_index_job_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    job_id: &str,
    document_id: &str,
    attempt_count: i64,
    error_message: &str,
) -> Result<KnowledgeIndexJobDto, ApiError> {
    if attempt_count >= INDEX_JOB_MAX_ATTEMPTS {
        return fail_index_job_blocking(database, tenant, job_id, document_id, error_message);
    }

    validate_id(job_id, "job_id")?;
    validate_id(document_id, "document_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| {
                store.retry_or_fail_index_job(
                    tenant,
                    job_id,
                    document_id,
                    attempt_count,
                    error_message,
                )
            })
            .map_err(database_error);
    }
    let mut conn = database.connect().map_err(database_error)?;
    let now = now_ms();
    let retry_after_ms = now.saturating_add(index_job_retry_delay_ms(attempt_count));
    let retry_message = format!(
        "attempt {attempt_count}/{INDEX_JOB_MAX_ATTEMPTS} failed: {error_message}; retrying"
    );
    let tx = conn.transaction().map_err(sql_error)?;
    tx.execute(
        "UPDATE knowledge_documents SET status = ?1, error_message = ?2, updated_at_ms = ?3 \
         WHERE platform_id = ?4 AND company_id = ?5 AND id = ?6",
        params![
            document_status_as_str(&KnowledgeDocumentStatus::Pending),
            retry_message,
            now,
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            document_id,
        ],
    )
    .map_err(sql_error)?;
    tx.execute(
        "UPDATE knowledge_index_jobs \
             SET status = ?1, error_message = ?2, updated_at_ms = ?3, retry_after_ms = ?4, \
             lease_expires_at_ms = 0, finished_at_ms = NULL \
             WHERE platform_id = ?5 AND company_id = ?6 AND id = ?7",
        params![
            index_job_status_as_str(&KnowledgeIndexJobStatus::Queued),
            retry_message,
            now,
            retry_after_ms,
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            job_id,
        ],
    )
    .map_err(sql_error)?;
    tx.commit().map_err(sql_error)?;

    query_index_job(&conn, tenant, job_id)?
        .ok_or_else(|| ApiError::not_found(format!("knowledge index job not found: {job_id}")))
}

fn mark_index_job_failed_tx(
    tx: &Transaction<'_>,
    tenant: &TenantScope,
    job_id: &str,
    document_id: &str,
    error_message: &str,
    now: u64,
) -> Result<(), ApiError> {
    tx.execute(
        "DELETE FROM knowledge_chunks_fts \
         WHERE platform_id = ?1 AND company_id = ?2 AND document_id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
    )
    .map_err(sql_error)?;
    tx.execute(
        "DELETE FROM knowledge_chunks \
         WHERE platform_id = ?1 AND company_id = ?2 AND document_id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
    )
    .map_err(sql_error)?;
    tx.execute(
        "UPDATE knowledge_documents SET status = ?1, error_message = ?2, updated_at_ms = ?3 \
         WHERE platform_id = ?4 AND company_id = ?5 AND id = ?6",
        params![
            document_status_as_str(&KnowledgeDocumentStatus::Failed),
            error_message,
            now,
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            document_id,
        ],
    )
    .map_err(sql_error)?;
    tx.execute(
        "UPDATE knowledge_index_jobs \
             SET status = ?1, error_message = ?2, payload_json = '', updated_at_ms = ?3, \
             retry_after_ms = 0, lease_expires_at_ms = 0, finished_at_ms = ?4 \
             WHERE platform_id = ?5 AND company_id = ?6 AND id = ?7",
        params![
            index_job_status_as_str(&KnowledgeIndexJobStatus::Failed),
            error_message,
            now,
            now,
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            job_id,
        ],
    )
    .map_err(sql_error)?;
    Ok(())
}

fn load_document_for_reindex_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    document_id: &str,
) -> Result<ReindexKnowledgeDocument, ApiError> {
    validate_id(document_id, "document_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.load_document_for_reindex(tenant, document_id))
            .map_err(database_error)?
            .ok_or_else(|| {
                ApiError::not_found(format!("knowledge document not found: {document_id}"))
            });
    }
    let conn = database.connect().map_err(database_error)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, dataset_id, name, content, metadata_json, enabled \
             FROM knowledge_documents \
             WHERE platform_id = ?1 AND company_id = ?2 AND id = ?3",
        )
        .map_err(sql_error)?;
    let document = stmt
        .query_row(
            params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
            |row| {
                let metadata_json: String = row.get(4)?;
                let metadata = serde_json::from_str(&metadata_json).unwrap_or(Value::Null);
                Ok(StoredKnowledgeDocument {
                    id: row.get(0)?,
                    dataset_id: row.get(1)?,
                    body: KnowledgeDocumentCreateRequest {
                        name: row.get(2)?,
                        content: row.get(3)?,
                        metadata,
                        enabled: row.get::<_, i64>(5)? != 0,
                    },
                })
            },
        )
        .optional()
        .map_err(sql_error)?
        .ok_or_else(|| {
            ApiError::not_found(format!("knowledge document not found: {document_id}"))
        })?;
    drop(stmt);
    let dataset = query_dataset(&conn, tenant, &document.dataset_id)?.ok_or_else(|| {
        ApiError::not_found(format!("knowledge dataset not found: {}", document.dataset_id))
    })?;
    conn.execute(
        "UPDATE knowledge_documents SET status = ?1, error_message = '', updated_at_ms = ?2 \
         WHERE platform_id = ?3 AND company_id = ?4 AND id = ?5",
        params![
            document_status_as_str(&KnowledgeDocumentStatus::Processing),
            now_ms(),
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            document_id,
        ],
    )
    .map_err(sql_error)?;

    Ok(ReindexKnowledgeDocument { document, dataset })
}

fn reindex_document_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    document_id: &str,
    chunks: Vec<PreparedKnowledgeChunk>,
) -> Result<KnowledgeDocumentDto, ApiError> {
    validate_id(document_id, "document_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        let store = PostgresKnowledgeStore::new(database.clone()).map_err(database_error)?;
        return match store.reindex_document(tenant, document_id, chunks) {
            Ok(Some(document)) => Ok(document),
            Ok(None) => {
                Err(ApiError::not_found(format!("knowledge document not found: {document_id}")))
            }
            Err(error) => {
                let message = error.to_string();
                let _ = store.mark_document_failed(tenant, document_id, &message);
                Err(database_error(error))
            }
        };
    }
    let mut conn = database.connect().map_err(database_error)?;
    let document = query_document_for_index(&conn, tenant, document_id)?.ok_or_else(|| {
        ApiError::not_found(format!("knowledge document not found: {document_id}"))
    })?;
    let now = now_ms();
    let result = (|| {
        let tx = conn.transaction().map_err(sql_error)?;
        replace_document_chunks_tx(
            &tx,
            tenant,
            &document.dataset_id,
            document_id,
            document.body.name.trim(),
            &document.body.metadata,
            document.body.enabled,
            chunks,
            now,
        )?;
        tx.execute(
            "UPDATE knowledge_documents \
                 SET status = ?1, error_message = '', char_count = ?2, archived_at_ms = NULL, \
                 updated_at_ms = ?3 WHERE platform_id = ?4 AND company_id = ?5 AND id = ?6",
            params![
                final_document_status(document.body.enabled),
                i64::try_from(unicode_char_count(&document.body.content)).unwrap_or(i64::MAX),
                now,
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                document_id
            ],
        )
        .map_err(sql_error)?;
        tx.commit().map_err(sql_error)
    })();
    if let Err(error) = result {
        mark_document_failed_conn(&conn, tenant, document_id, &error.to_string())?;
        return Err(error);
    }

    query_document(&conn, tenant, document_id)?
        .ok_or_else(|| ApiError::internal("knowledge document was not saved"))
}

fn mark_document_failed_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    document_id: &str,
    error_message: &str,
) -> Result<KnowledgeDocumentDto, ApiError> {
    validate_id(document_id, "document_id")?;
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.mark_document_failed(tenant, document_id, error_message))
            .map_err(database_error)?
            .ok_or_else(|| {
                ApiError::not_found(format!("knowledge document not found: {document_id}"))
            });
    }
    let conn = database.connect().map_err(database_error)?;
    mark_document_failed_conn(&conn, tenant, document_id, error_message)?;
    query_document(&conn, tenant, document_id)?
        .ok_or_else(|| ApiError::not_found(format!("knowledge document not found: {document_id}")))
}

fn mark_document_failed_conn(
    conn: &Connection,
    tenant: &TenantScope,
    document_id: &str,
    error_message: &str,
) -> Result<(), ApiError> {
    conn.execute(
        "UPDATE knowledge_documents SET status = ?1, error_message = ?2, updated_at_ms = ?3 \
         WHERE platform_id = ?4 AND company_id = ?5 AND id = ?6",
        params![
            document_status_as_str(&KnowledgeDocumentStatus::Failed),
            error_message,
            now_ms(),
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            document_id,
        ],
    )
    .map_err(sql_error)?;
    Ok(())
}

fn query_document_for_index(
    conn: &Connection,
    tenant: &TenantScope,
    document_id: &str,
) -> Result<Option<StoredKnowledgeDocument>, ApiError> {
    conn.query_row(
        "SELECT id, dataset_id, name, content, metadata_json, enabled \
         FROM knowledge_documents \
         WHERE platform_id = ?1 AND company_id = ?2 AND id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
        |row| {
            let metadata_json: String = row.get(4)?;
            let metadata = serde_json::from_str(&metadata_json).unwrap_or(Value::Null);
            Ok(StoredKnowledgeDocument {
                id: row.get(0)?,
                dataset_id: row.get(1)?,
                body: KnowledgeDocumentCreateRequest {
                    name: row.get(2)?,
                    content: row.get(3)?,
                    metadata,
                    enabled: row.get::<_, i64>(5)? != 0,
                },
            })
        },
    )
    .optional()
    .map_err(sql_error)
}

fn query_index_job(
    conn: &Connection,
    tenant: &TenantScope,
    job_id: &str,
) -> Result<Option<KnowledgeIndexJobDto>, ApiError> {
    conn.query_row(
        "SELECT id, dataset_id, document_id, status, error_message, created_at_ms, updated_at_ms, \
         started_at_ms, finished_at_ms FROM knowledge_index_jobs \
         WHERE platform_id = ?1 AND company_id = ?2 AND id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), job_id],
        index_job_from_row,
    )
    .optional()
    .map_err(sql_error)
}

fn replace_document_chunks_tx(
    tx: &Transaction<'_>,
    tenant: &TenantScope,
    dataset_id: &str,
    document_id: &str,
    document_name: &str,
    document_metadata: &Value,
    document_enabled: bool,
    chunks: Vec<PreparedKnowledgeChunk>,
    now: u64,
) -> Result<(), ApiError> {
    tx.execute(
        "DELETE FROM knowledge_chunks_fts \
         WHERE platform_id = ?1 AND company_id = ?2 AND document_id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
    )
    .map_err(sql_error)?;
    tx.execute(
        "DELETE FROM knowledge_chunks \
         WHERE platform_id = ?1 AND company_id = ?2 AND document_id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
    )
    .map_err(sql_error)?;

    let chunk_ids = (0..chunks.len()).map(|_| Uuid::new_v4().to_string()).collect::<Vec<String>>();
    let indexed_positions = chunks
        .iter()
        .enumerate()
        .filter_map(|(index, chunk)| chunk.indexed.then_some(index))
        .collect::<Vec<_>>();
    let parent_positions = chunks
        .iter()
        .enumerate()
        .filter_map(|(index, chunk)| {
            (chunk.chunk_type == KnowledgeChunkType::ParentText).then_some(index)
        })
        .collect::<Vec<_>>();

    for (index, chunk) in chunks.into_iter().enumerate() {
        let chunk_id = &chunk_ids[index];
        let parent_chunk_id = chunk
            .parent_position
            .and_then(|parent_position| chunk_ids.get(parent_position))
            .map(String::as_str);
        let prev_chunk_id = previous_link(&chunk_ids, &indexed_positions, index)
            .or_else(|| previous_link(&chunk_ids, &parent_positions, index));
        let next_chunk_id = next_link(&chunk_ids, &indexed_positions, index)
            .or_else(|| next_link(&chunk_ids, &parent_positions, index));
        let chunk_metadata =
            chunk_metadata(document_metadata, document_name, chunk.ordinal, &chunk.metadata);
        let chunk_metadata_json = serde_json::to_string(&chunk_metadata).map_err(|error| {
            ApiError::bad_request(format!("document chunk metadata is invalid: {error}"))
        })?;
        let index_content_hash = content_hash(&chunk.index_content);
        tx.execute(
            "INSERT INTO knowledge_chunks \
             (platform_id, company_id, id, dataset_id, document_id, ordinal, title, content, metadata_json, chunk_type, \
              start_at, end_at, parent_chunk_id, prev_chunk_id, next_chunk_id, context_header, \
              index_content_hash, embedding, enabled, created_at_ms, updated_at_ms) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)",
            params![
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                chunk_id,
                dataset_id,
                document_id,
                i64::try_from(chunk.ordinal).unwrap_or(i64::MAX),
                chunk.title.as_str(),
                chunk.content.as_str(),
                chunk_metadata_json,
                chunk_type_as_str(&chunk.chunk_type),
                i64::try_from(chunk.start_at).unwrap_or(i64::MAX),
                i64::try_from(chunk.end_at).unwrap_or(i64::MAX),
                parent_chunk_id,
                prev_chunk_id,
                next_chunk_id,
                chunk.context_header,
                index_content_hash,
                chunk.embedding,
                bool_to_i64(document_enabled),
                now,
                now,
            ],
        )
        .map_err(sql_error)?;
        if chunk.indexed {
            tx.execute(
                "INSERT INTO knowledge_chunks_fts \
                 (platform_id, company_id, chunk_id, dataset_id, document_id, title, content) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    tenant.platform_id().as_ref(),
                    tenant.company_id().as_ref(),
                    chunk_id,
                    dataset_id,
                    document_id,
                    chunk.title.as_str(),
                    indexed_text(&chunk.title, &chunk.index_content),
                ],
            )
            .map_err(sql_error)?;
        }
    }
    Ok(())
}

fn delete_document_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    document_id: &str,
) -> Result<KnowledgeDocumentDto, ApiError> {
    validate_id(document_id, "document_id")?;
    let conn = database.connect().map_err(database_error)?;
    let document = query_document(&conn, tenant, document_id)?.ok_or_else(|| {
        ApiError::not_found(format!("knowledge document not found: {document_id}"))
    })?;
    conn.execute(
        "DELETE FROM knowledge_chunks_fts \
         WHERE platform_id = ?1 AND company_id = ?2 AND document_id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
    )
    .map_err(sql_error)?;
    conn.execute(
        "DELETE FROM knowledge_chunks \
         WHERE platform_id = ?1 AND company_id = ?2 AND document_id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
    )
    .map_err(sql_error)?;
    conn.execute(
        "DELETE FROM knowledge_documents \
         WHERE platform_id = ?1 AND company_id = ?2 AND id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
    )
    .map_err(sql_error)?;
    Ok(document)
}

fn update_document_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    document_id: &str,
    body: KnowledgeDocumentPatchRequest,
) -> Result<KnowledgeDocumentDto, ApiError> {
    validate_id(document_id, "document_id")?;
    validate_document_patch_request(&body)?;
    if database.provider() == DatabaseProvider::Postgres {
        let store = PostgresKnowledgeStore::new(database).map_err(database_error)?;
        let current =
            store.get_document(tenant, document_id).map_err(database_error)?.ok_or_else(|| {
                ApiError::not_found(format!("knowledge document not found: {document_id}"))
            })?;
        ensure_document_state_mutable(&current, &body)?;
        let name = body.name.as_deref().map(str::trim).filter(|value| !value.is_empty());
        let now = now_ms();
        let (enabled, status, archived_at_ms, _) =
            resolve_document_state_patch(&current, body.enabled, body.archived, now)?;
        return store
            .update_document(tenant, document_id, name, enabled, &status, archived_at_ms, now)
            .map_err(database_error)?
            .ok_or_else(|| ApiError::internal("knowledge document was not saved"));
    }
    let mut conn = database.connect().map_err(database_error)?;
    let now = now_ms();
    let tx = conn.transaction().map_err(sql_error)?;
    let current = query_document_tx(&tx, tenant, document_id)?.ok_or_else(|| {
        ApiError::not_found(format!("knowledge document not found: {document_id}"))
    })?;
    ensure_document_state_mutable(&current, &body)?;
    let name = body.name.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let (enabled, status, archived_at_ms, chunk_enabled) =
        resolve_document_state_patch(&current, body.enabled, body.archived, now)?;
    tx.execute(
        "UPDATE knowledge_documents \
             SET name = COALESCE(?1, name), enabled = ?2, status = ?3, archived_at_ms = ?4, \
             error_message = '', updated_at_ms = ?5 \
             WHERE platform_id = ?6 AND company_id = ?7 AND id = ?8",
        params![
            name,
            bool_to_i64(enabled),
            document_status_as_str(&status),
            archived_at_ms.map(|value| i64::try_from(value).unwrap_or(i64::MAX)),
            now,
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            document_id,
        ],
    )
    .map_err(sql_error)?;
    set_document_chunks_enabled_tx(&tx, tenant, document_id, chunk_enabled, now)?;
    tx.commit().map_err(sql_error)?;
    query_document(&conn, tenant, document_id)?
        .ok_or_else(|| ApiError::internal("knowledge document was not saved"))
}

fn batch_update_documents_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    body: KnowledgeDocumentsBatchActionRequest,
) -> Result<Vec<KnowledgeDocumentDto>, ApiError> {
    if body.document_ids.is_empty() {
        return Err(ApiError::bad_request("knowledge document_ids must not be empty"));
    }
    let mut conn = database.connect().map_err(database_error)?;
    let now = now_ms();
    let mut document_ids = Vec::new();
    for document_id in body.document_ids {
        validate_id(&document_id, "document_id")?;
        if !document_ids.iter().any(|existing| existing == &document_id) {
            document_ids.push(document_id);
        }
    }
    let tx = conn.transaction().map_err(sql_error)?;
    let mut current_documents = Vec::with_capacity(document_ids.len());
    for document_id in &document_ids {
        let current = query_document_tx(&tx, tenant, document_id)?.ok_or_else(|| {
            ApiError::not_found(format!("knowledge document not found: {document_id}"))
        })?;
        ensure_document_status_actionable(&current)?;
        current_documents.push(current);
    }

    for current in &current_documents {
        let (enabled, status, archived_at_ms, chunk_enabled) =
            resolve_document_state_batch(body.action.clone(), now);
        tx.execute(
            "UPDATE knowledge_documents \
                 SET enabled = ?1, status = ?2, archived_at_ms = ?3, error_message = '', \
                 updated_at_ms = ?4 \
                 WHERE platform_id = ?5 AND company_id = ?6 AND id = ?7",
            params![
                bool_to_i64(enabled),
                document_status_as_str(&status),
                archived_at_ms.map(|value| i64::try_from(value).unwrap_or(i64::MAX)),
                now,
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                current.id,
            ],
        )
        .map_err(sql_error)?;
        set_document_chunks_enabled_tx(&tx, tenant, &current.id, chunk_enabled, now)?;
    }

    tx.commit().map_err(sql_error)?;
    let mut documents = Vec::with_capacity(document_ids.len());
    for document_id in document_ids {
        documents.push(
            query_document(&conn, tenant, &document_id)?
                .ok_or_else(|| ApiError::internal("knowledge document was not saved"))?,
        );
    }
    Ok(documents)
}

fn retrieve_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    request: KnowledgeRetrieveRequest,
    scope: RetrievalScope,
    queries: Vec<(Vec<String>, Vec<f32>)>,
    vector_weight: f32,
    keyword_weight: f32,
) -> Result<KnowledgeRetrieveResponse, ApiError> {
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database).map_err(database_error)?.retrieve(
            tenant,
            request,
            scope,
            queries,
            vector_weight,
            keyword_weight,
        );
    }
    let conn = database.connect().map_err(database_error)?;
    let filter = request.metadata_filter.clone();
    conn.create_scalar_function(
        "knowledge_matches",
        1,
        rusqlite::functions::FunctionFlags::SQLITE_UTF8,
        move |ctx| {
            if filter.is_none() {
                return Ok(true);
            }
            let metadata = serde_json::from_str(&ctx.get::<String>(0)?).unwrap_or(Value::Null);
            Ok(metadata_matches(&metadata, &filter))
        },
    )
    .map_err(sql_error)?;
    let top_k = request.top_k.clamp(1, MAX_TOP_K);
    let candidate_limit = (top_k * 5).clamp(top_k, MAX_CANDIDATES);
    let mut keyword_results = Vec::new();
    for dataset in &scope.keyword_datasets {
        let one = std::slice::from_ref(dataset);
        let mut hits = retrieve_fts_candidates(&conn, tenant, &request, one)?;
        if hits.is_empty() {
            hits = retrieve_like_candidates(&conn, tenant, &request, one)?;
        }
        keyword_results.extend(hits);
    }
    let mut vector_results = Vec::new();
    for (datasets, embedding) in queries {
        vector_results.extend(retrieve_vector_candidates(
            &conn, tenant, &datasets, &embedding, candidate_limit,
        )?);
    }
    vector_results.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
    vector_results.truncate(candidate_limit);
    let merged = merge_retrieval_scores(
        &vector_results,
        &keyword_results,
        vector_weight,
        keyword_weight,
        candidate_limit,
    );
    let ids = merged.iter().map(|hit| hit.id.clone()).collect::<Vec<_>>();
    let loaded = load_candidates(&conn, tenant, &ids)?;
    let mut chunks = ranked_chunks(
        &request,
        &scope.rerank_dataset_ids,
        merged,
        loaded,
        &keyword_results,
        &vector_results,
        top_k,
    );
    if request.include_context {
        enrich_chunk_contexts(&conn, tenant, &mut chunks)?;
    }
    increment_recall_counts(&conn, tenant, &chunks)?;

    Ok(KnowledgeRetrieveResponse { chunks })
}

fn retrieve_fts_candidates(
    conn: &Connection,
    tenant: &TenantScope,
    request: &KnowledgeRetrieveRequest,
    datasets: &[KeywordRetrievalDataset],
) -> Result<Vec<RetrievedCandidate>, ApiError> {
    if datasets.is_empty() {
        return Ok(Vec::new());
    }
    let fts_query = fts_query_from_text(&request.query);
    if fts_query.is_empty() {
        return Ok(Vec::new());
    }
    let mut candidates = Vec::new();
    for dataset in datasets {
        let limit = keyword_limit(dataset.keyword_count);
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = conn
            .prepare(
                "SELECT c.id, bm25(knowledge_chunks_fts) AS rank \
	         FROM knowledge_chunks_fts \
	         JOIN knowledge_chunks c \
	           ON c.platform_id = knowledge_chunks_fts.platform_id \
	          AND c.company_id = knowledge_chunks_fts.company_id \
	          AND c.id = knowledge_chunks_fts.chunk_id \
	         JOIN knowledge_documents d \
	           ON d.platform_id = c.platform_id AND d.company_id = c.company_id \
	          AND d.id = c.document_id \
	         WHERE knowledge_chunks_fts.platform_id = ?1 \
	           AND knowledge_chunks_fts.company_id = ?2 \
	           AND knowledge_chunks_fts MATCH ?3 AND c.enabled = 1 AND d.enabled = 1 \
	           AND d.status = 'completed' AND knowledge_matches(c.metadata_json) AND c.dataset_id = ?4 \
	         ORDER BY rank ASC, c.updated_at_ms DESC, c.id ASC LIMIT ?5",
            )
            .map_err(sql_error)?;
        match stmt.query_map(
            params![
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                fts_query,
                dataset.id,
                limit_i64,
            ],
            |row| {
                let id: String = row.get(0)?;
                let rank: f64 = row.get(1)?;
                Ok(RetrievedCandidate {
                    id,
                    score: fts_score(rank),
                    source: RetrievalSource::FullText,
                })
            },
        ) {
            Ok(rows) => candidates.extend(rows.collect::<Result<Vec<_>, _>>().map_err(sql_error)?),
            Err(error) => {
                tracing::debug!(target: "vw_agent::knowledge", %error, "FTS query failed");
            }
        }
    }
    Ok(candidates)
}

fn retrieve_like_candidates(
    conn: &Connection,
    tenant: &TenantScope,
    request: &KnowledgeRetrieveRequest,
    datasets: &[KeywordRetrievalDataset],
) -> Result<Vec<RetrievedCandidate>, ApiError> {
    if datasets.is_empty() {
        return Ok(Vec::new());
    }
    let like_pattern = like_pattern(&request.query);
    let mut candidates = Vec::new();
    for dataset in datasets {
        let limit = keyword_limit(dataset.keyword_count);
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.dataset_id, c.document_id, c.title, c.content, c.metadata_json, \
         c.ordinal, c.chunk_type, c.start_at, c.end_at, c.parent_chunk_id, c.prev_chunk_id, \
         c.next_chunk_id, c.context_header \
	         FROM knowledge_chunks c \
	         JOIN knowledge_documents d \
	           ON d.platform_id = c.platform_id AND d.company_id = c.company_id \
	          AND d.id = c.document_id \
	         WHERE c.platform_id = ?1 AND c.company_id = ?2 \
	         AND c.enabled = 1 AND d.enabled = 1 AND d.status = 'completed' AND knowledge_matches(c.metadata_json) \
	         AND c.chunk_type != 'parent_text' AND c.dataset_id = ?3 \
	         AND (c.title LIKE ?4 ESCAPE '\\' OR c.content LIKE ?5 ESCAPE '\\') \
	         ORDER BY c.updated_at_ms DESC, c.id ASC LIMIT ?6",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map(
                params![
                    tenant.platform_id().as_ref(),
                    tenant.company_id().as_ref(),
                    dataset.id,
                    like_pattern,
                    like_pattern,
                    limit_i64,
                ],
                |row| {
                    let chunk = chunk_from_row(row, None, KnowledgeMatchType::FullText)?;
                    let score = like_score(&chunk, &request.query);
                    Ok(RetrievedCandidate {
                        id: chunk.id,
                        score,
                        source: RetrievalSource::FullText,
                    })
                },
            )
            .map_err(sql_error)?;
        candidates.extend(rows.collect::<Result<Vec<_>, _>>().map_err(sql_error)?);
    }
    Ok(candidates)
}

// Chunk UUIDs change whenever indexing replaces vectors. Only reuse decoded
// values after the current query has rechecked tenant, filters and document state.
#[derive(Default)]
struct VectorSnapshot {
    scope: (String, String, String),
    vectors: std::collections::HashMap<String, Arc<[f32]>>,
}
static LAST_VECTORS: std::sync::Mutex<Option<Arc<VectorSnapshot>>> = std::sync::Mutex::new(None);

fn retrieve_vector_candidates(
    conn: &Connection,
    tenant: &TenantScope,
    dataset_ids: &[String],
    query_embedding: &[f32],
    limit: usize,
) -> Result<Vec<RetrievedCandidate>, ApiError> {
    if dataset_ids.is_empty() {
        return Ok(Vec::new());
    }
    let dataset_filter = dataset_filter_sql("c", dataset_ids.len());
    let scope = (
        conn.path().unwrap_or_default().to_owned(),
        tenant.platform_id().as_ref().to_owned(),
        tenant.company_id().as_ref().to_owned(),
    );
    let previous = LAST_VECTORS
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().filter(|v| !scope.0.is_empty() && v.scope == scope).cloned())
        .unwrap_or_default();
    let lookup = previous.clone();
    conn.create_scalar_function(
        "knowledge_cached",
        1,
        rusqlite::functions::FunctionFlags::SQLITE_UTF8,
        move |ctx| Ok(lookup.vectors.contains_key(&ctx.get::<String>(0)?)),
    )
    .map_err(sql_error)?;
    let mut next = VectorSnapshot { scope, ..Default::default() };
    let mut remaining = 32 * 1024 * 1024usize;
    let sql = format!(
        "SELECT c.id, CASE WHEN knowledge_cached(c.id) THEN NULL ELSE c.embedding END \
         FROM knowledge_chunks c \
	         JOIN knowledge_documents d \
	           ON d.platform_id = c.platform_id AND d.company_id = c.company_id \
	          AND d.id = c.document_id \
	         WHERE c.platform_id = ? AND c.company_id = ? \
	         AND c.embedding IS NOT NULL AND c.enabled = 1 AND d.enabled = 1 \
	         AND d.status = 'completed' AND knowledge_matches(c.metadata_json){dataset_filter}",
    );
    let mut params_vec = Vec::<&dyn rusqlite::ToSql>::new();
    let platform_id: &str = tenant.platform_id().as_ref();
    let company_id: &str = tenant.company_id().as_ref();
    params_vec.push(&platform_id);
    params_vec.push(&company_id);
    for dataset_id in dataset_ids {
        params_vec.push(dataset_id);
    }
    let mut stmt = conn.prepare(&sql).map_err(sql_error)?;
    let rows = stmt
        .query_map(params_from_iter(params_vec), |row| {
            let id: String = row.get(0)?;
            let embedding = match previous.vectors.get(&id) {
                Some(vector) => vector.clone(),
                None => Arc::<[f32]>::from(vector::bytes_to_vec(
                    row.get_ref(1)?.as_blob().map_err(|_| rusqlite::Error::InvalidQuery)?,
                )),
            };
            Ok((id, embedding))
        })
        .map_err(sql_error)?;
    let mut scored = super::VectorHits::default();
    for row in rows {
        let (id, embedding) = row.map_err(sql_error)?;
        let score = vector::cosine_similarity(query_embedding, &embedding);
        let cost = std::mem::size_of_val(embedding.as_ref()) + id.len() + 96;
        if cost <= remaining && !next.scope.0.is_empty() {
            remaining -= cost;
            next.vectors.insert(id.clone(), embedding);
        }
        scored.insert(id, score, limit);
    }
    if let Ok(mut slot) = LAST_VECTORS.lock() {
        *slot = Some(Arc::new(next));
    }
    Ok(scored.finish())
}

fn query_dataset(
    conn: &Connection,
    tenant: &TenantScope,
    dataset_id: &str,
) -> Result<Option<KnowledgeDatasetDto>, ApiError> {
    conn.query_row(
        "SELECT id, name, description, chunking_mode, indexing_mode, retrieval_mode, \
         keyword_count, top_k, score_threshold_enabled, score_threshold, rerank_enabled, \
         embedding_model, rerank_model, created_at_ms, updated_at_ms \
	         FROM knowledge_datasets \
	         WHERE platform_id = ?1 AND company_id = ?2 AND id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), dataset_id],
        |row| dataset_from_row(conn, tenant, row),
    )
    .optional()
    .map_err(sql_error)
}

fn query_document(
    conn: &Connection,
    tenant: &TenantScope,
    document_id: &str,
) -> Result<Option<KnowledgeDocumentDto>, ApiError> {
    conn.query_row(
        "SELECT id, dataset_id, name, metadata_json, enabled, created_at_ms, updated_at_ms, \
         status, error_message, content_hash, char_count, recall_count, archived_at_ms \
	         FROM knowledge_documents \
	         WHERE platform_id = ?1 AND company_id = ?2 AND id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
        |row| document_from_row(conn, tenant, row),
    )
    .optional()
    .map_err(sql_error)
}

fn query_document_tx(
    tx: &Transaction<'_>,
    tenant: &TenantScope,
    document_id: &str,
) -> Result<Option<KnowledgeDocumentDto>, ApiError> {
    tx.query_row(
        "SELECT id, dataset_id, name, metadata_json, enabled, created_at_ms, updated_at_ms, \
         status, error_message, content_hash, char_count, recall_count, archived_at_ms \
	         FROM knowledge_documents \
	         WHERE platform_id = ?1 AND company_id = ?2 AND id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
        |row| document_from_row(tx, tenant, row),
    )
    .optional()
    .map_err(sql_error)
}

fn load_candidates(
    conn: &Connection,
    tenant: &TenantScope,
    ids: &[String],
) -> Result<BTreeMap<String, KnowledgeChunkDto>, ApiError> {
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut stmt = conn
        .prepare(
            "SELECT id, dataset_id, document_id, title, content, metadata_json, ordinal,
             chunk_type, start_at, end_at, parent_chunk_id, prev_chunk_id, next_chunk_id,
             context_header FROM knowledge_chunks WHERE platform_id=?1 AND company_id=?2 AND
             enabled=1 AND id IN (SELECT value FROM json_each(?3))",
        )
        .map_err(sql_error)?;
    stmt.query_map(
        params![
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            json!(ids).to_string()
        ],
        |row| {
            let chunk = chunk_from_row(row, None, KnowledgeMatchType::FullText)?;
            Ok((chunk.id.clone(), chunk))
        },
    )
    .map_err(sql_error)?
    .collect::<rusqlite::Result<_>>()
    .map_err(sql_error)
}

fn query_chunk(
    conn: &Connection,
    tenant: &TenantScope,
    chunk_id: &str,
    score: Option<f64>,
    match_type: KnowledgeMatchType,
) -> Result<Option<KnowledgeChunkDto>, ApiError> {
    conn.query_row(
        "SELECT id, dataset_id, document_id, title, content, metadata_json, ordinal, chunk_type, \
         start_at, end_at, parent_chunk_id, prev_chunk_id, next_chunk_id, context_header \
	         FROM knowledge_chunks WHERE platform_id = ?1 AND company_id = ?2 \
	         AND id = ?3 AND enabled = 1",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), chunk_id],
        |row| chunk_from_row(row, score, match_type),
    )
    .optional()
    .map_err(sql_error)
}

fn enrich_chunk_contexts(
    conn: &Connection,
    tenant: &TenantScope,
    chunks: &mut [KnowledgeChunkDto],
) -> Result<(), ApiError> {
    for chunk in chunks {
        if chunk.chunk_type == KnowledgeChunkType::Qa {
            continue;
        }
        if let Some(parent_chunk_id) = chunk.parent_chunk_id.as_deref() {
            if let Some(parent) =
                query_chunk(conn, tenant, parent_chunk_id, None, KnowledgeMatchType::Parent)?
            {
                chunk.context = non_empty_context(parent.content);
                if chunk.matched_content.is_none() {
                    chunk.matched_content = Some(chunk.content.clone());
                }
            }
            continue;
        }
        if chunk.chunk_type != KnowledgeChunkType::Text {
            continue;
        }
        chunk.context = nearby_text_context(conn, tenant, chunk)?;
    }
    Ok(())
}

fn nearby_text_context(
    conn: &Connection,
    tenant: &TenantScope,
    chunk: &KnowledgeChunkDto,
) -> Result<Option<String>, ApiError> {
    let mut linked_chunks = Vec::new();
    for chunk_id in
        [chunk.prev_chunk_id.as_deref(), Some(chunk.id.as_str()), chunk.next_chunk_id.as_deref()]
            .into_iter()
            .flatten()
    {
        if let Some(candidate) =
            query_chunk(conn, tenant, chunk_id, None, KnowledgeMatchType::Nearby)?
            && candidate.document_id == chunk.document_id
                && candidate.chunk_type == KnowledgeChunkType::Text
            {
                linked_chunks.push(candidate);
            }
    }
    Ok(non_empty_context(merge_text_chunks(&linked_chunks, "\n")))
}

fn dataset_from_row(
    conn: &Connection,
    tenant: &TenantScope,
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<KnowledgeDatasetDto> {
    let id: String = row.get(0)?;
    Ok(KnowledgeDatasetDto {
        id: id.clone(),
        name: row.get(1)?,
        description: row.get(2)?,
        chunking_mode: parse_chunking_mode(row.get::<_, String>(3)?.as_str()),
        indexing_mode: parse_indexing_mode(row.get::<_, String>(4)?.as_str()),
        retrieval_mode: parse_retrieval_mode(row.get::<_, String>(5)?.as_str()),
        keyword_count: read_usize(row, 6)?,
        top_k: read_usize(row, 7)?,
        score_threshold_enabled: row.get::<_, i64>(8)? != 0,
        score_threshold: row.get(9)?,
        rerank_enabled: row.get::<_, i64>(10)? != 0,
        embedding_model: row.get(11)?,
        rerank_model: row.get(12)?,
        capabilities: dataset_capabilities(
            &parse_indexing_mode(row.get::<_, String>(4)?.as_str()),
            &parse_retrieval_mode(row.get::<_, String>(5)?.as_str()),
            row.get::<_, i64>(10)? != 0,
        ),
        document_count: count_by_dataset(conn, tenant, "knowledge_documents", &id)?,
        chunk_count: count_by_dataset(conn, tenant, "knowledge_chunks", &id)?,
        created_at_ms: read_u64(row, 13)?,
        updated_at_ms: read_u64(row, 14)?,
    })
}

fn document_from_row(
    conn: &Connection,
    tenant: &TenantScope,
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<KnowledgeDocumentDto> {
    let id: String = row.get(0)?;
    let metadata_json: String = row.get(3)?;
    let enabled = row.get::<_, i64>(4)? != 0;
    let status = parse_document_status(row.get::<_, String>(7)?.as_str(), enabled);
    Ok(KnowledgeDocumentDto {
        id: id.clone(),
        dataset_id: row.get(1)?,
        name: row.get(2)?,
        metadata: serde_json::from_str(&metadata_json).unwrap_or(Value::Null),
        enabled,
        status,
        error_message: row.get(8)?,
        content_hash: row.get(9)?,
        chunk_count: count_by_document(conn, tenant, &id)?,
        char_count: read_u64(row, 10)?,
        recall_count: read_u64(row, 11)?,
        archived_at_ms: read_optional_u64(row, 12)?,
        created_at_ms: read_u64(row, 5)?,
        updated_at_ms: read_u64(row, 6)?,
    })
}

fn chunk_from_row(
    row: &rusqlite::Row<'_>,
    score: Option<f64>,
    match_type: KnowledgeMatchType,
) -> rusqlite::Result<KnowledgeChunkDto> {
    let metadata_json: String = row.get(5)?;
    let metadata = serde_json::from_str(&metadata_json).unwrap_or(Value::Null);
    let matched_content = matched_content_from_metadata(&metadata);
    Ok(KnowledgeChunkDto {
        keyword_score: None,
        vector_score: None,
        fusion_score: None,
        id: row.get(0)?,
        dataset_id: row.get(1)?,
        document_id: row.get(2)?,
        title: row.get(3)?,
        content: row.get(4)?,
        metadata,
        score,
        ordinal: read_usize(row, 6)?,
        chunk_type: parse_chunk_type(row.get::<_, String>(7)?.as_str()),
        start_at: read_usize(row, 8)?,
        end_at: read_usize(row, 9)?,
        parent_chunk_id: row.get(10)?,
        prev_chunk_id: row.get(11)?,
        next_chunk_id: row.get(12)?,
        matched_content,
        match_type,
        context: None,
    })
}

fn index_job_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<KnowledgeIndexJobDto> {
    Ok(KnowledgeIndexJobDto {
        id: row.get(0)?,
        dataset_id: row.get(1)?,
        document_id: row.get(2)?,
        status: parse_index_job_status(row.get::<_, String>(3)?.as_str()),
        error_message: row.get(4)?,
        created_at_ms: read_u64(row, 5)?,
        updated_at_ms: read_u64(row, 6)?,
        started_at_ms: read_optional_u64(row, 7)?,
        finished_at_ms: read_optional_u64(row, 8)?,
    })
}

fn count_by_dataset(
    conn: &Connection,
    tenant: &TenantScope,
    table: &str,
    dataset_id: &str,
) -> rusqlite::Result<u64> {
    let sql = format!(
        "SELECT COUNT(*) FROM {table} \
         WHERE platform_id = ?1 AND company_id = ?2 AND dataset_id = ?3"
    );
    let count: i64 = conn.query_row(
        &sql,
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), dataset_id],
        |row| row.get(0),
    )?;
    Ok(u64::try_from(count).unwrap_or_default())
}

fn count_by_document(
    conn: &Connection,
    tenant: &TenantScope,
    document_id: &str,
) -> rusqlite::Result<u64> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM knowledge_chunks \
         WHERE platform_id = ?1 AND company_id = ?2 AND document_id = ?3",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), document_id],
        |row| row.get(0),
    )?;
    Ok(u64::try_from(count).unwrap_or_default())
}

fn validate_document_patch_request(body: &KnowledgeDocumentPatchRequest) -> Result<(), ApiError> {
    if body.name.as_deref().is_some_and(|value| value.trim().is_empty()) {
        return Err(ApiError::bad_request("knowledge document name must not be empty"));
    }
    if matches!(body.enabled, Some(false)) && matches!(body.archived, Some(true)) {
        return Err(ApiError::bad_request(
            "knowledge document cannot be disabled and archived at the same time",
        ));
    }
    Ok(())
}

fn ensure_document_state_mutable(
    current: &KnowledgeDocumentDto,
    body: &KnowledgeDocumentPatchRequest,
) -> Result<(), ApiError> {
    if body.enabled.is_some() || body.archived.is_some() {
        ensure_document_status_actionable(current)?;
    }
    Ok(())
}

fn ensure_document_status_actionable(current: &KnowledgeDocumentDto) -> Result<(), ApiError> {
    match current.status {
        KnowledgeDocumentStatus::Pending | KnowledgeDocumentStatus::Processing => {
            Err(ApiError::bad_request(format!(
                "knowledge document {} cannot change state while status is {}",
                current.id,
                document_status_as_str(&current.status)
            )))
        }
        _ => Ok(()),
    }
}

fn resolve_document_state_patch(
    current: &KnowledgeDocumentDto,
    enabled: Option<bool>,
    archived: Option<bool>,
    now: u64,
) -> Result<(bool, KnowledgeDocumentStatus, Option<u64>, bool), ApiError> {
    if matches!(enabled, Some(false)) && matches!(archived, Some(true)) {
        return Err(ApiError::bad_request(
            "knowledge document cannot be disabled and archived at the same time",
        ));
    }
    if archived == Some(true) {
        return Ok((true, KnowledgeDocumentStatus::Archived, Some(now), false));
    }
    if enabled == Some(false) {
        return Ok((false, KnowledgeDocumentStatus::Disabled, None, false));
    }
    if enabled == Some(true) {
        return Ok((true, KnowledgeDocumentStatus::Completed, None, true));
    }
    if archived == Some(false) && current.status == KnowledgeDocumentStatus::Archived {
        return Ok((true, KnowledgeDocumentStatus::Completed, None, true));
    }
    Ok((
        current.enabled,
        current.status.clone(),
        current.archived_at_ms,
        current.enabled && current.status == KnowledgeDocumentStatus::Completed,
    ))
}

fn resolve_document_state_batch(
    action: KnowledgeDocumentsBatchAction,
    now: u64,
) -> (bool, KnowledgeDocumentStatus, Option<u64>, bool) {
    match action {
        KnowledgeDocumentsBatchAction::Enable => {
            (true, KnowledgeDocumentStatus::Completed, None, true)
        }
        KnowledgeDocumentsBatchAction::Disable => {
            (false, KnowledgeDocumentStatus::Disabled, None, false)
        }
        KnowledgeDocumentsBatchAction::Archive => {
            (true, KnowledgeDocumentStatus::Archived, Some(now), false)
        }
    }
}

fn set_document_chunks_enabled_tx(
    tx: &Transaction<'_>,
    tenant: &TenantScope,
    document_id: &str,
    enabled: bool,
    now: u64,
) -> Result<(), ApiError> {
    tx.execute(
        "UPDATE knowledge_chunks SET enabled = ?1, updated_at_ms = ?2 \
         WHERE platform_id = ?3 AND company_id = ?4 AND document_id = ?5",
        params![
            bool_to_i64(enabled),
            now,
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            document_id,
        ],
    )
    .map_err(sql_error)?;
    Ok(())
}

fn increment_recall_counts(
    conn: &Connection,
    tenant: &TenantScope,
    chunks: &[KnowledgeChunkDto],
) -> Result<(), ApiError> {
    let mut counts = BTreeMap::<&str, u64>::new();
    for chunk in chunks {
        *counts.entry(chunk.document_id.as_str()).or_default() += 1;
    }
    if !counts.is_empty() {
        conn.execute(
            "UPDATE knowledge_documents SET recall_count=recall_count+hits.value FROM
             json_each(?3) hits WHERE platform_id=?1 AND company_id=?2 AND
             knowledge_documents.id=hits.key",
            params![
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                json!(counts).to_string()
            ],
        )
        .map_err(sql_error)?;
    }
    Ok(())
}

fn ensure_dataset_exists(
    conn: &Connection,
    tenant: &TenantScope,
    dataset_id: &str,
) -> Result<(), ApiError> {
    if query_dataset(conn, tenant, dataset_id)?.is_some() {
        Ok(())
    } else {
        Err(ApiError::not_found(format!("knowledge dataset not found: {dataset_id}")))
    }
}

fn validate_dataset_scope(
    conn: &Connection,
    tenant: &TenantScope,
    dataset_ids: &[String],
) -> Result<(), ApiError> {
    for dataset_id in dataset_ids {
        validate_id(dataset_id, "dataset_id")?;
        ensure_dataset_exists(conn, tenant, dataset_id)?;
    }
    Ok(())
}

fn resolve_retrieval_scope_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    dataset_ids: &[String],
) -> Result<RetrievalScope, ApiError> {
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .map_err(database_error)?
            .resolve_retrieval_scope(tenant, dataset_ids);
    }
    let conn = database.connect().map_err(database_error)?;
    validate_dataset_scope(&conn, tenant, dataset_ids)?;
    let mut keyword_dataset_ids = Vec::new();
    let mut vector_datasets = BTreeMap::<Option<String>, Vec<String>>::new();
    let mut rerank_dataset_ids = Vec::new();
    for (dataset_id, retrieval_mode, rerank_enabled, keyword_count, model) in
        query_retrieval_modes(&conn, tenant, dataset_ids)?
    {
        if rerank_enabled {
            rerank_dataset_ids.push(dataset_id.clone());
        }
        match retrieval_mode {
            KnowledgeRetrievalMode::FullText => {
                keyword_dataset_ids.push(KeywordRetrievalDataset { id: dataset_id, keyword_count });
            }
            KnowledgeRetrievalMode::Vector => vector_datasets.entry(model).or_default().push(dataset_id),
            KnowledgeRetrievalMode::Hybrid => {
                keyword_dataset_ids
                    .push(KeywordRetrievalDataset { id: dataset_id.clone(), keyword_count });
                vector_datasets.entry(model).or_default().push(dataset_id);
            }
        }
    }
    Ok(RetrievalScope {
        keyword_datasets: keyword_dataset_ids,
        vector_datasets,
        rerank_dataset_ids,
    })
}

fn query_retrieval_modes(
    conn: &Connection,
    tenant: &TenantScope,
    dataset_ids: &[String],
) -> Result<Vec<(String, KnowledgeRetrievalMode, bool, usize, Option<String>)>, ApiError> {
    let sql = if dataset_ids.is_empty() {
        "SELECT id, retrieval_mode, rerank_enabled, keyword_count, embedding_model \
	         FROM knowledge_datasets WHERE platform_id = ? AND company_id = ? ORDER BY id ASC"
            .to_string()
    } else {
        let placeholders = (0..dataset_ids.len()).map(|_| "?").collect::<Vec<_>>().join(", ");
        format!(
            "SELECT id, retrieval_mode, rerank_enabled, keyword_count, embedding_model \
	             FROM knowledge_datasets WHERE platform_id = ? AND company_id = ? \
             AND id IN ({placeholders}) ORDER BY id ASC"
        )
    };
    let mut params_vec = Vec::<&dyn rusqlite::ToSql>::new();
    let platform_id: &str = tenant.platform_id().as_ref();
    let company_id: &str = tenant.company_id().as_ref();
    params_vec.push(&platform_id);
    params_vec.push(&company_id);
    for dataset_id in dataset_ids {
        params_vec.push(dataset_id);
    }
    let mut stmt = conn.prepare(&sql).map_err(sql_error)?;
    let rows = stmt
        .query_map(params_from_iter(params_vec), |row| {
            let id: String = row.get(0)?;
            let retrieval_mode: String = row.get(1)?;
            let rerank_enabled = row.get::<_, i64>(2)? != 0;
            Ok((id, parse_retrieval_mode(&retrieval_mode), rerank_enabled, read_usize(row, 3)?, row.get(4)?))
        })
        .map_err(sql_error)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sql_error)
}

fn validate_dataset_request(
    body: &KnowledgeDatasetCreateRequest,
    vector_available: bool,
    configured_embedding_model: Option<&str>,
) -> Result<(), ApiError> {
    if body.name.trim().is_empty() {
        return Err(ApiError::bad_request("knowledge dataset name is required"));
    }
    if body.keyword_count == 0 {
        return Err(ApiError::bad_request("knowledge keyword_count must be greater than 0"));
    }
    if body.top_k == 0 {
        return Err(ApiError::bad_request("knowledge top_k must be greater than 0"));
    }
    if !(0.0..=1.0).contains(&body.score_threshold) {
        return Err(ApiError::bad_request("knowledge score_threshold must be between 0 and 1"));
    }
    if body.indexing_mode == KnowledgeIndexingMode::HighQuality && !vector_available {
        return Err(ApiError::not_implemented(
            "high_quality knowledge indexing requires an embedding provider",
        ));
    }
    if body.retrieval_mode != KnowledgeRetrievalMode::FullText && !vector_available {
        return Err(ApiError::not_implemented(
            "vector and hybrid knowledge retrieval require a vector backend",
        ));
    }
    if let Some(requested_model) =
        body.embedding_model.as_deref().map(str::trim).filter(|value| !value.is_empty())
    {
        let Some(configured_model) = configured_embedding_model else {
            return Err(ApiError::bad_request(
                "knowledge embedding_model requires configured knowledge embedding provider",
            ));
        };
        if requested_model != configured_model {
            return Err(ApiError::bad_request(format!(
                "per-dataset embedding_model override is not supported; configured model is {configured_model}"
            )));
        }
    }
    if body.rerank_model.as_deref().is_some_and(|value| !value.trim().is_empty()) {
        let requested_model = body.rerank_model.as_deref().unwrap_or_default().trim();
        if requested_model != "local-rerank-v1" {
            return Err(ApiError::bad_request(
                "knowledge rerank_model only supports local-rerank-v1",
            ));
        }
    }
    Ok(())
}

fn validate_document_request(body: &KnowledgeDocumentCreateRequest) -> Result<(), ApiError> {
    if body.name.trim().is_empty() {
        return Err(ApiError::bad_request("knowledge document name is required"));
    }
    if body.content.trim().is_empty() {
        return Err(ApiError::bad_request("knowledge document content is required"));
    }
    if !matches!(body.metadata, Value::Null | Value::Object(_)) {
        return Err(ApiError::bad_request("knowledge document metadata must be an object"));
    }
    Ok(())
}

fn validate_import_enqueue_request(body: &KnowledgeDocumentImportRequest) -> Result<(), ApiError> {
    clean_import_filename(&body.filename)?;
    if body.content_base64.trim().is_empty() {
        return Err(ApiError::bad_request("knowledge import content_base64 is required"));
    }
    if !matches!(body.metadata, Value::Null | Value::Object(_)) {
        return Err(ApiError::bad_request("knowledge import metadata must be an object"));
    }
    Ok(())
}

fn validate_retrieve_request(request: &KnowledgeRetrieveRequest) -> Result<(), ApiError> {
    if request.query.trim().is_empty() {
        return Err(ApiError::bad_request("knowledge retrieve query is required"));
    }
    if request.top_k == 0 {
        return Err(ApiError::bad_request("knowledge retrieve top_k must be greater than 0"));
    }
    if request.score_threshold.is_some_and(|value| !(0.0..=1.0).contains(&value)) {
        return Err(ApiError::bad_request(
            "knowledge retrieve score_threshold must be between 0 and 1",
        ));
    }
    if request
        .metadata_filter
        .as_ref()
        .is_some_and(|value| !matches!(value, Value::Null | Value::Object(_)))
    {
        return Err(ApiError::bad_request("knowledge metadata_filter must be an object"));
    }
    Ok(())
}

fn migrate_schema(conn: &Connection, tenant: &TenantScope) -> Result<(), ApiError> {
    add_column_if_missing(
        conn,
        "knowledge_datasets",
        "chunking_mode",
        "ALTER TABLE knowledge_datasets ADD COLUMN chunking_mode TEXT NOT NULL DEFAULT 'general'",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_datasets",
        "keyword_count",
        "ALTER TABLE knowledge_datasets ADD COLUMN keyword_count INTEGER NOT NULL DEFAULT 10",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_datasets",
        "top_k",
        "ALTER TABLE knowledge_datasets ADD COLUMN top_k INTEGER NOT NULL DEFAULT 10",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_datasets",
        "score_threshold_enabled",
        "ALTER TABLE knowledge_datasets ADD COLUMN score_threshold_enabled INTEGER NOT NULL DEFAULT 0",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_datasets",
        "score_threshold",
        "ALTER TABLE knowledge_datasets ADD COLUMN score_threshold REAL NOT NULL DEFAULT 0.15",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_datasets",
        "rerank_enabled",
        "ALTER TABLE knowledge_datasets ADD COLUMN rerank_enabled INTEGER NOT NULL DEFAULT 0",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_documents",
        "status",
        "ALTER TABLE knowledge_documents ADD COLUMN status TEXT NOT NULL DEFAULT 'completed'",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_documents",
        "error_message",
        "ALTER TABLE knowledge_documents ADD COLUMN error_message TEXT NOT NULL DEFAULT ''",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_documents",
        "content_hash",
        "ALTER TABLE knowledge_documents ADD COLUMN content_hash TEXT NOT NULL DEFAULT ''",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_documents",
        "char_count",
        "ALTER TABLE knowledge_documents ADD COLUMN char_count INTEGER NOT NULL DEFAULT 0",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_documents",
        "recall_count",
        "ALTER TABLE knowledge_documents ADD COLUMN recall_count INTEGER NOT NULL DEFAULT 0",
    )?;
    if !column_exists(conn, "knowledge_documents", "archived_at_ms")? {
        conn.execute("ALTER TABLE knowledge_documents ADD COLUMN archived_at_ms INTEGER", [])
            .map_err(sql_error)?;
    }
    conn.execute(
        "UPDATE knowledge_documents SET char_count = length(content) \
	         WHERE platform_id = ?1 AND company_id = ?2 \
         AND char_count = 0 AND content != ''",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref()],
    )
    .map_err(sql_error)?;
    add_column_if_missing(
        conn,
        "knowledge_index_jobs",
        "attempt_count",
        "ALTER TABLE knowledge_index_jobs ADD COLUMN attempt_count INTEGER NOT NULL DEFAULT 0",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_index_jobs",
        "retry_after_ms",
        "ALTER TABLE knowledge_index_jobs ADD COLUMN retry_after_ms INTEGER NOT NULL DEFAULT 0",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_index_jobs",
        "lease_expires_at_ms",
        "ALTER TABLE knowledge_index_jobs ADD COLUMN lease_expires_at_ms INTEGER NOT NULL DEFAULT 0",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_chunks",
        "chunk_type",
        "ALTER TABLE knowledge_chunks ADD COLUMN chunk_type TEXT NOT NULL DEFAULT 'text'",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_chunks",
        "start_at",
        "ALTER TABLE knowledge_chunks ADD COLUMN start_at INTEGER NOT NULL DEFAULT 0",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_chunks",
        "end_at",
        "ALTER TABLE knowledge_chunks ADD COLUMN end_at INTEGER NOT NULL DEFAULT 0",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_chunks",
        "parent_chunk_id",
        "ALTER TABLE knowledge_chunks ADD COLUMN parent_chunk_id TEXT",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_chunks",
        "prev_chunk_id",
        "ALTER TABLE knowledge_chunks ADD COLUMN prev_chunk_id TEXT",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_chunks",
        "next_chunk_id",
        "ALTER TABLE knowledge_chunks ADD COLUMN next_chunk_id TEXT",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_chunks",
        "context_header",
        "ALTER TABLE knowledge_chunks ADD COLUMN context_header TEXT NOT NULL DEFAULT ''",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_chunks",
        "index_content_hash",
        "ALTER TABLE knowledge_chunks ADD COLUMN index_content_hash TEXT NOT NULL DEFAULT ''",
    )?;
    add_column_if_missing(
        conn,
        "knowledge_index_jobs",
        "import_hash",
        "ALTER TABLE knowledge_index_jobs ADD COLUMN import_hash TEXT",
    )?;
    conn.execute("CREATE INDEX IF NOT EXISTS knowledge_import_lookup ON knowledge_index_jobs(platform_id,company_id,dataset_id,import_hash)",[]).map_err(sql_error)?;
    if !column_exists(conn, "knowledge_chunks", "embedding")? {
        conn.execute("ALTER TABLE knowledge_chunks ADD COLUMN embedding BLOB", [])
            .map_err(sql_error)?;
    }
    Ok(())
}

fn add_column_if_missing(
    conn: &Connection,
    table: &str,
    column: &str,
    sql: &str,
) -> Result<(), ApiError> {
    if !column_exists(conn, table, column)? {
        conn.execute(sql, []).map_err(sql_error)?;
    }
    Ok(())
}

fn column_exists(conn: &Connection, table: &str, column: &str) -> Result<bool, ApiError> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})")).map_err(sql_error)?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1)).map_err(sql_error)?;
    for row in rows {
        if row.map_err(sql_error)? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

fn reject_unscoped_knowledge_schema(conn: &Connection) -> anyhow::Result<()> {
    for table in [
        "knowledge_datasets",
        "knowledge_documents",
        "knowledge_index_jobs",
        "knowledge_chunks",
        "knowledge_chunks_fts",
        "knowledge_embedding_cache",
    ] {
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [table],
            |row| row.get(0),
        )?;
        if exists
            && (!column_exists(conn, table, "platform_id")?
                || !column_exists(conn, table, "company_id")?)
        {
            anyhow::bail!(
                "unsupported unscoped knowledge schema: table {table} must contain platform_id and company_id"
            );
        }
    }
    Ok(())
}

fn dataset_filter_sql(alias: &str, dataset_count: usize) -> String {
    if dataset_count == 0 {
        return String::new();
    }
    let placeholders = (0..dataset_count).map(|_| "?").collect::<Vec<_>>().join(", ");
    format!(" AND {alias}.dataset_id IN ({placeholders})")
}

fn fts_query_from_text(query: &str) -> String {
    search_terms(query)
        .iter()
        .map(|term| quote_fts_term(term))
        .filter(|term| !term.is_empty())
        .collect::<Vec<_>>()
        .join(" OR ")
}

fn quote_fts_term(term: &str) -> String {
    let escaped = term.trim().replace('"', "\"\"");
    if escaped.is_empty() { String::new() } else { format!("\"{escaped}\"") }
}

fn fts_score(rank: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation)]
    let score = 0.5 - rank / (2.0 * (0.001 + rank.abs()));
    score as f32
}

#[cfg(test)]
fn read_embedding_cache_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    hash: &str,
) -> Result<Option<Vec<f32>>, ApiError> {
    Ok(read_cached_vectors(database, tenant, &[hash.to_owned()])?
        .remove(hash)
        .map(|v| vector::bytes_to_vec(&v)))
}

fn read_cached_vectors(
    database: GlobalDatabase,
    tenant: &TenantScope,
    keys: &[String],
) -> Result<BTreeMap<String, Vec<u8>>, ApiError> {
    if database.provider() == DatabaseProvider::Postgres {
        let mut conn = database.connect_postgres().map_err(database_error)?;
        let rows = conn
            .query(
                "UPDATE knowledge_embedding_cache SET accessed_at_ms=$4 WHERE platform_id=$1 AND
             company_id=$2 AND content_hash=ANY($3) RETURNING content_hash, embedding",
                &[
                    &tenant.platform_id().as_ref(),
                    &tenant.company_id().as_ref(),
                    &keys,
                    &i64::try_from(now_ms()).unwrap_or(i64::MAX),
                ],
            )
            .map_err(|error| database_error(error.into()))?;
        return Ok(rows.iter().map(|row| (row.get(0), row.get(1))).collect());
    }
    let conn = database.connect().map_err(database_error)?;
    let mut stmt = conn
        .prepare(
            "UPDATE knowledge_embedding_cache SET accessed_at_ms=?4 WHERE platform_id=?1 AND
             company_id=?2 AND content_hash IN (SELECT value FROM json_each(?3)) RETURNING
             content_hash, embedding",
        )
        .map_err(sql_error)?;
    stmt.query_map(
        params![
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            json!(keys).to_string(),
            now_ms()
        ],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(sql_error)?
    .collect::<rusqlite::Result<_>>()
    .map_err(sql_error)
}

#[cfg(test)]
fn write_embedding_cache_blocking(
    database: GlobalDatabase,
    tenant: &TenantScope,
    hash: &str,
    embedding: Vec<u8>,
    cache_size: usize,
) -> Result<(), ApiError> {
    write_cached_vectors(database, tenant, vec![(hash.to_owned(), embedding)], cache_size)
}

fn write_cached_vectors(
    database: GlobalDatabase,
    tenant: &TenantScope,
    updates: Vec<(String, Vec<u8>)>,
    cache_size: usize,
) -> Result<(), ApiError> {
    if database.provider() == DatabaseProvider::Postgres {
        return PostgresKnowledgeStore::new(database)
            .and_then(|store| store.write_embeddings(tenant, updates, cache_size))
            .map_err(database_error);
    }
    let mut db = database.connect().map_err(database_error)?;
    let conn = db.transaction().map_err(sql_error)?;
    let now = now_ms();
    {
        let mut stmt = conn
            .prepare(
                "INSERT OR REPLACE INTO knowledge_embedding_cache (platform_id, company_id,
             content_hash, embedding, created_at_ms, accessed_at_ms) VALUES (?1, ?2, ?3, ?4,
             ?5, ?5)",
            )
            .map_err(sql_error)?;
        for (hash, embedding) in updates {
            stmt.execute(params![
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                hash,
                embedding,
                now
            ])
            .map_err(sql_error)?;
        }
    }
    let cache_size = i64::try_from(cache_size).unwrap_or(i64::MAX);
    conn.execute(
        "DELETE FROM knowledge_embedding_cache \
         WHERE platform_id = ?1 AND company_id = ?2 AND content_hash IN (
	            SELECT content_hash FROM knowledge_embedding_cache
	            WHERE platform_id = ?1 AND company_id = ?2
	            ORDER BY accessed_at_ms ASC
	            LIMIT MAX(0, (
                SELECT COUNT(*) FROM knowledge_embedding_cache
                WHERE platform_id = ?1 AND company_id = ?2
            ) - ?3)
	        )",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), cache_size],
    )
    .map_err(sql_error)?;
    conn.commit().map_err(sql_error)
}

fn unicode_char_count(text: &str) -> u64 {
    u64::try_from(text.chars().count()).unwrap_or(u64::MAX)
}

fn bool_to_i64(value: bool) -> i64 {
    if value { 1 } else { 0 }
}

fn dataset_needs_embedding(dataset: &KnowledgeDatasetDto) -> bool {
    dataset.indexing_mode == KnowledgeIndexingMode::HighQuality
        || dataset.retrieval_mode != KnowledgeRetrievalMode::FullText
}

fn read_u64(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<u64> {
    let value: i64 = row.get(index)?;
    Ok(u64::try_from(value).unwrap_or_default())
}

fn read_usize(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<usize> {
    let value: i64 = row.get(index)?;
    Ok(usize::try_from(value).unwrap_or_default())
}

fn read_optional_u64(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<Option<u64>> {
    let value: Option<i64> = row.get(index)?;
    Ok(value.map(|value| u64::try_from(value).unwrap_or_default()))
}

fn sql_error(error: rusqlite::Error) -> ApiError {
    ApiError::internal(format!("knowledge sqlite error: {error}"))
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod store_tests;
