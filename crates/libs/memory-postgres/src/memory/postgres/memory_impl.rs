use super::super::traits::{Memory, MemoryCategory, MemoryEntry};
use super::PostgresMemory;
use anyhow::{Context, Result};
use async_trait::async_trait;
use chrono::Utc;
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
struct StoreValues {
    key: String,
    content: String,
    category: String,
    session_id: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
struct ListFilters {
    category: Option<String>,
    session_id: Option<String>,
}

impl PostgresMemory {
    fn store_values(
        key: &str,
        content: &str,
        category: MemoryCategory,
        session_id: Option<&str>,
    ) -> StoreValues {
        StoreValues {
            key: key.to_string(),
            content: content.to_string(),
            category: Self::category_to_str(&category),
            session_id: session_id.map(str::to_string),
        }
    }

    fn store_statement(qualified_table: &str) -> String {
        format!(
            "
                INSERT INTO {qualified_table}
                    (id, key, content, category, created_at, updated_at, session_id)
                VALUES
                    ($1, $2, $3, $4, $5, $6, $7)
                ON CONFLICT (key) DO UPDATE SET
                    content = EXCLUDED.content,
                    category = EXCLUDED.category,
                    updated_at = EXCLUDED.updated_at,
                    session_id = EXCLUDED.session_id
                "
        )
    }

    fn normalized_recall_query(query: &str) -> String {
        query.trim().to_string()
    }

    fn recall_statement(qualified_table: &str) -> String {
        format!(
            "
                SELECT id, key, content, category, created_at, session_id,
                       (
                         CASE WHEN key ILIKE '%' || $1 || '%' THEN 2.0 ELSE 0.0 END +
                         CASE WHEN content ILIKE '%' || $1 || '%' THEN 1.0 ELSE 0.0 END
                       ) AS score
                FROM {qualified_table}
                WHERE ($2::TEXT IS NULL OR session_id = $2)
                  AND ($1 = '' OR key ILIKE '%' || $1 || '%' OR content ILIKE '%' || $1 || '%')
                ORDER BY score DESC, updated_at DESC
                LIMIT $3
                "
        )
    }

    #[allow(clippy::cast_possible_wrap)]
    fn limit_to_i64(limit: usize) -> i64 {
        limit as i64
    }

    fn get_statement(qualified_table: &str) -> String {
        format!(
            "
                SELECT id, key, content, category, created_at, session_id
                FROM {qualified_table}
                WHERE key = $1
                LIMIT 1
                "
        )
    }

    fn list_filters(category: Option<&MemoryCategory>, session_id: Option<&str>) -> ListFilters {
        ListFilters {
            category: category.map(Self::category_to_str),
            session_id: session_id.map(str::to_string),
        }
    }

    fn list_statement(qualified_table: &str) -> String {
        format!(
            "
                SELECT id, key, content, category, created_at, session_id
                FROM {qualified_table}
                WHERE ($1::TEXT IS NULL OR category = $1)
                  AND ($2::TEXT IS NULL OR session_id = $2)
                ORDER BY updated_at DESC
                "
        )
    }

    fn forget_statement(qualified_table: &str) -> String {
        format!("DELETE FROM {qualified_table} WHERE key = $1")
    }

    fn count_statement(qualified_table: &str) -> String {
        format!("SELECT COUNT(*) FROM {qualified_table}")
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Memory for PostgresMemory {
    fn name(&self) -> &str {
        "postgres"
    }

    async fn store(
        &self,
        key: &str,
        content: &str,
        category: MemoryCategory,
        session_id: Option<&str>,
    ) -> Result<()> {
        let client = self.client.clone();
        let qualified_table = self.qualified_table.clone();
        let values = Self::store_values(key, content, category, session_id);

        tokio::task::spawn_blocking(move || -> Result<()> {
            let now = Utc::now();
            let mut client = client.lock();
            let stmt = Self::store_statement(&qualified_table);

            let id = Uuid::new_v4().to_string();
            client.execute(
                &stmt,
                &[
                    &id,
                    &values.key,
                    &values.content,
                    &values.category,
                    &now,
                    &now,
                    &values.session_id,
                ],
            )?;
            Ok(())
        })
        .await?
    }

    async fn recall(
        &self,
        query: &str,
        limit: usize,
        session_id: Option<&str>,
    ) -> Result<Vec<MemoryEntry>> {
        let client = self.client.clone();
        let qualified_table = self.qualified_table.clone();
        let query = Self::normalized_recall_query(query);
        let sid = session_id.map(str::to_string);

        tokio::task::spawn_blocking(move || -> Result<Vec<MemoryEntry>> {
            let mut client = client.lock();
            let stmt = Self::recall_statement(&qualified_table);

            let limit_i64 = Self::limit_to_i64(limit);
            let rows = client.query(&stmt, &[&query, &sid, &limit_i64])?;
            rows.iter().map(Self::row_to_entry).collect::<Result<Vec<MemoryEntry>>>()
        })
        .await?
    }

    async fn get(&self, key: &str) -> Result<Option<MemoryEntry>> {
        let client = self.client.clone();
        let qualified_table = self.qualified_table.clone();
        let key = key.to_string();

        tokio::task::spawn_blocking(move || -> Result<Option<MemoryEntry>> {
            let mut client = client.lock();
            let stmt = Self::get_statement(&qualified_table);

            let row = client.query_opt(&stmt, &[&key])?;
            row.as_ref().map(Self::row_to_entry).transpose()
        })
        .await?
    }

    async fn list(
        &self,
        category: Option<&MemoryCategory>,
        session_id: Option<&str>,
    ) -> Result<Vec<MemoryEntry>> {
        let client = self.client.clone();
        let qualified_table = self.qualified_table.clone();
        let filters = Self::list_filters(category, session_id);

        tokio::task::spawn_blocking(move || -> Result<Vec<MemoryEntry>> {
            let mut client = client.lock();
            let stmt = Self::list_statement(&qualified_table);

            let category_ref = filters.category.as_deref();
            let session_ref = filters.session_id.as_deref();
            let rows = client.query(&stmt, &[&category_ref, &session_ref])?;
            rows.iter().map(Self::row_to_entry).collect::<Result<Vec<MemoryEntry>>>()
        })
        .await?
    }

    async fn forget(&self, key: &str) -> Result<bool> {
        let client = self.client.clone();
        let qualified_table = self.qualified_table.clone();
        let key = key.to_string();

        tokio::task::spawn_blocking(move || -> Result<bool> {
            let mut client = client.lock();
            let stmt = Self::forget_statement(&qualified_table);
            let deleted = client.execute(&stmt, &[&key])?;
            Ok(deleted > 0)
        })
        .await?
    }

    async fn count(&self) -> Result<usize> {
        let client = self.client.clone();
        let qualified_table = self.qualified_table.clone();

        tokio::task::spawn_blocking(move || -> Result<usize> {
            let mut client = client.lock();
            let stmt = Self::count_statement(&qualified_table);
            let count: i64 = client.query_one(&stmt, &[])?.get(0);
            let count =
                usize::try_from(count).context("PostgreSQL returned a negative memory count")?;
            Ok(count)
        })
        .await?
    }

    async fn health_check(&self) -> bool {
        let client = self.client.clone();
        tokio::task::spawn_blocking(move || client.lock().simple_query("SELECT 1").is_ok())
            .await
            .unwrap_or(false)
    }
}

#[cfg(test)]
#[path = "memory_impl_tests.rs"]
mod memory_impl_tests;
