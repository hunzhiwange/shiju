use super::paths;
use anyhow::Result;
use chrono::{Duration, Local};
use parking_lot::Mutex;
#[cfg(not(target_arch = "wasm32"))]
use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub struct ResponseCache {
    #[cfg(not(target_arch = "wasm32"))]
    conn: Mutex<Connection>,

    #[allow(dead_code)]
    db_path: PathBuf,

    ttl_minutes: i64,

    max_entries: usize,
}

impl ResponseCache {
    pub fn new(workspace_dir: &Path, ttl_minutes: u32, max_entries: usize) -> Result<Self> {
        let storage_dir = paths::workspace_data_dir(workspace_dir)?;
        let db_dir = storage_dir.join("memory");

        #[cfg(not(target_arch = "wasm32"))]
        std::fs::create_dir_all(&db_dir)?;

        let db_path = db_dir.join("response_cache.db");

        #[cfg(not(target_arch = "wasm32"))]
        {
            let conn = Connection::open(&db_path)?;

            conn.execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA synchronous  = NORMAL;
                 PRAGMA temp_store   = MEMORY;",
            )?;

            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS response_cache (
                    prompt_hash TEXT PRIMARY KEY,
                    model       TEXT NOT NULL,
                    response    TEXT NOT NULL,
                    token_count INTEGER NOT NULL DEFAULT 0,
                    created_at  TEXT NOT NULL,
                    accessed_at TEXT NOT NULL,
                    hit_count   INTEGER NOT NULL DEFAULT 0
                );
                CREATE INDEX IF NOT EXISTS idx_rc_accessed ON response_cache(accessed_at);
                CREATE INDEX IF NOT EXISTS idx_rc_created ON response_cache(created_at);",
            )?;

            Ok(Self {
                conn: Mutex::new(conn),
                db_path,
                ttl_minutes: i64::from(ttl_minutes),
                max_entries,
            })
        }

        #[cfg(target_arch = "wasm32")]
        {
            Ok(Self { db_path, ttl_minutes: i64::from(ttl_minutes), max_entries })
        }
    }

    pub fn cache_key(model: &str, system_prompt: Option<&str>, user_prompt: &str) -> String {
        let mut hasher = Sha256::new();

        hasher.update(model.as_bytes());
        hasher.update(b"|");

        if let Some(sys) = system_prompt {
            hasher.update(sys.as_bytes());
        }
        hasher.update(b"|");

        hasher.update(user_prompt.as_bytes());

        let hash = hasher.finalize();
        hex::encode(hash)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn get(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();

        let now = Local::now();
        let cutoff = (now - Duration::minutes(self.ttl_minutes)).to_rfc3339();

        let mut stmt = conn.prepare(
            "SELECT response FROM response_cache
             WHERE prompt_hash = ?1 AND created_at > ?2",
        )?;

        let result: Option<String> = stmt.query_row(params![key, cutoff], |row| row.get(0)).ok();

        if result.is_some() {
            let now_str = now.to_rfc3339();
            conn.execute(
                "UPDATE response_cache
                 SET accessed_at = ?1, hit_count = hit_count + 1
                 WHERE prompt_hash = ?2",
                params![now_str, key],
            )?;
        }

        Ok(result)
    }

    #[cfg(target_arch = "wasm32")]
    pub fn get(&self, _key: &str) -> Result<Option<String>> {
        Ok(None)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn put(&self, key: &str, model: &str, response: &str, token_count: u32) -> Result<()> {
        let conn = self.conn.lock();

        let now = Local::now().to_rfc3339();

        conn.execute(
            "INSERT OR REPLACE INTO response_cache
             (prompt_hash, model, response, token_count, created_at, accessed_at, hit_count)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
            params![key, model, response, token_count, now, now],
        )?;

        let cutoff = (Local::now() - Duration::minutes(self.ttl_minutes)).to_rfc3339();
        conn.execute("DELETE FROM response_cache WHERE created_at <= ?1", params![cutoff])?;

        #[allow(clippy::cast_possible_wrap)]
        let max = self.max_entries as i64;
        conn.execute(
            "DELETE FROM response_cache WHERE prompt_hash IN (
                SELECT prompt_hash FROM response_cache
                ORDER BY accessed_at ASC
                LIMIT MAX(0, (SELECT COUNT(*) FROM response_cache) - ?1)
            )",
            params![max],
        )?;

        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    pub fn put(&self, _key: &str, _model: &str, _response: &str, _token_count: u32) -> Result<()> {
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn stats(&self) -> Result<(usize, u64, u64)> {
        let conn = self.conn.lock();

        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM response_cache", [], |row| row.get(0))?;

        let hits: i64 =
            conn.query_row("SELECT COALESCE(SUM(hit_count), 0) FROM response_cache", [], |row| {
                row.get(0)
            })?;

        let tokens_saved: i64 = conn.query_row(
            "SELECT COALESCE(SUM(token_count * hit_count), 0) FROM response_cache",
            [],
            |row| row.get(0),
        )?;

        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
        Ok((count as usize, hits as u64, tokens_saved as u64))
    }

    #[cfg(target_arch = "wasm32")]
    pub fn stats(&self) -> Result<(usize, u64, u64)> {
        Ok((0, 0, 0))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn clear(&self) -> Result<usize> {
        let conn = self.conn.lock();

        let affected = conn.execute("DELETE FROM response_cache", [])?;
        Ok(affected)
    }

    #[cfg(target_arch = "wasm32")]
    pub fn clear(&self) -> Result<usize> {
        Ok(0)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "tests.rs"]
mod tests;
