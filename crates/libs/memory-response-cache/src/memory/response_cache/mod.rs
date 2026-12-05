//! 响应缓存模块 —— 避免在重复提示上浪费令牌。
//!
//! 独立的 SQLite `response_cache.db` 与 `brain.db` 分离，可单独清理。
//! 条目按创建时间过期，写入时清理过期项并按最后访问时间驱逐超额项。
//! 默认 TTL 为 1 小时；缓存默认禁用，通过 `[memory] response_cache_enabled = true` 启用。
//!
//! # 示例
//!
//! ```ignore
//! use std::path::Path;
//! use memory_response_cache::memory::response_cache::ResponseCache;
//!
//! // 创建缓存实例（TTL 60 分钟，最大 1000 条记录）
//! let cache = ResponseCache::new(Path::new("./workspace"), 60, 1000)?;
//!
//! // 生成缓存键
//! let key = ResponseCache::cache_key("gpt-4", Some("You are helpful"), "What is Rust?");
//!
//! // 尝试从缓存获取响应
//! if let Some(response) = cache.get(&key)? {
//!     println!("缓存命中: {}", response);
//! } else {
//!     // 执行实际的 LLM 调用，然后存入缓存
//!     let response = call_llm(...);
//!     cache.put(&key, "gpt-4", &response, 150)?;
//! }
//! ```

use super::paths;
use anyhow::Result;
use chrono::{Duration, Local};
use parking_lot::Mutex;
#[cfg(not(target_arch = "wasm32"))]
use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// SQLite 响应缓存。连接由互斥锁保护；TTL 单位为分钟，容量按条目数限制。
pub struct ResponseCache {
    /// SQLite 数据库连接，使用 Mutex 保护以支持多线程访问
    /// 注意：在 wasm32 目标架构下不可用
    #[cfg(not(target_arch = "wasm32"))]
    conn: Mutex<Connection>,

    /// 数据库文件的完整路径
    /// 用于调试、日志记录和路径显示
    #[allow(dead_code)]
    db_path: PathBuf,

    /// 缓存条目的生存时间（分钟）
    /// 超过此时间的条目将被视为过期，在查询时被忽略并在写入时被清理
    ttl_minutes: i64,

    /// 缓存的最大条目数
    /// 当条目数超过此限制时，使用 LRU 策略删除最少访问的条目
    max_entries: usize,
}

impl ResponseCache {
    /// 创建或打开响应缓存数据库实例。
    ///
    /// 该方法会在用户态项目数据目录下创建 `memory/response_cache.db` 文件（如果不存在），
    /// 并初始化必要的数据库表结构和索引。
    ///
    /// # 参数
    ///
    /// - `workspace_dir`: 工作区根目录路径，仅用于派生用户态项目数据目录
    /// - `ttl_minutes`: 缓存条目的生存时间（分钟），过期条目将被自动清理
    /// - `max_entries`: 缓存的最大条目数，超出时使用 LRU 策略驱逐旧条目
    ///
    /// # 平台差异
    ///
    /// - 非 WASM 目标：创建完整的 SQLite 数据库实例
    /// - WASM 目标：创建空实例（缓存功能不可用，所有操作返回空结果）
    ///
    /// # 错误
    ///
    /// - 目录创建失败
    /// - 数据库连接失败
    /// - SQL 执行失败
    ///
    /// # 示例
    ///
    /// ```ignore
    /// use std::path::Path;
    ///
    /// // 创建缓存实例
    /// let cache = ResponseCache::new(
    ///     Path::new("./workspace"),
    ///     60,    // 60 分钟 TTL
    ///     1000   // 最多 1000 条记录
    /// )?;
    /// ```
    pub fn new(workspace_dir: &Path, ttl_minutes: u32, max_entries: usize) -> Result<Self> {
        let storage_dir = paths::workspace_data_dir(workspace_dir)?;
        let db_dir = storage_dir.join("memory");

        #[cfg(not(target_arch = "wasm32"))]
        std::fs::create_dir_all(&db_dir)?;

        let db_path = db_dir.join("response_cache.db");

        #[cfg(not(target_arch = "wasm32"))]
        {
            let conn = Connection::open(&db_path)?;

            // 设置 SQLite PRAGMA 选项以优化性能
            // - WAL 模式：提高并发读写性能
            // - NORMAL 同步：平衡数据安全性和写入性能
            // - 内存临时存储：加快临时表操作
            conn.execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA synchronous  = NORMAL;
                 PRAGMA temp_store   = MEMORY;",
            )?;

            // 创建缓存表和索引
            // - 主键：prompt_hash（基于提示内容的 SHA-256 哈希）
            // - 索引：accessed_at 和 created_at 用于过期清理和 LRU 驱逐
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

        // WASM 目标的空实现（缓存功能不可用）
        #[cfg(target_arch = "wasm32")]
        {
            Ok(Self { db_path, ttl_minutes: i64::from(ttl_minutes), max_entries })
        }
    }

    /// 根据模型和提示内容生成确定性的缓存键。
    ///
    /// 该方法使用 SHA-256 哈希算法，基于模型名称、系统提示和用户提示生成唯一的缓存键。
    /// 相同的输入组合总是产生相同的缓存键，确保缓存的一致性和可重复性。
    ///
    /// # 参数
    ///
    /// - `model`: 模型标识符（如 "gpt-4", "claude-3-opus" 等）
    /// - `system_prompt`: 可选的系统提示内容，定义 AI 的角色和行为
    /// - `user_prompt`: 用户的实际查询或指令
    ///
    /// # 返回值
    ///
    /// 返回 64 个十六进制字符组成的字符串（256 位哈希值的十六进制表示）
    ///
    /// # 哈希计算逻辑
    ///
    /// 哈希输入格式：`{model}|{system_prompt}|{user_prompt}`
    /// - 各部分用 `|` 分隔符连接
    /// - 系统提示为 `None` 时，该部分为空字符串
    ///
    /// # 示例
    ///
    /// ```ignore
    /// let key1 = ResponseCache::cache_key(
    ///     "gpt-4",
    ///     Some("You are a helpful assistant"),
    ///     "What is Rust?"
    /// );
    /// // key1 = "a1b2c3d4e5..." (64个字符的十六进制字符串)
    ///
    /// let key2 = ResponseCache::cache_key(
    ///     "gpt-4",
    ///     None,
    ///     "What is Rust?"
    /// );
    /// // key2 与 key1 不同，因为系统提示不同
    /// ```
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

    /// 从缓存中查找响应。
    ///
    /// 根据缓存键查找匹配的响应。如果找到且未过期，则返回响应内容；
    /// 否则返回 `None`。命中时会自动更新访问时间和命中计数。
    ///
    /// # 参数
    ///
    /// - `key`: 由 `cache_key()` 方法生成的缓存键
    ///
    /// # 返回值
    ///
    /// - `Ok(Some(String))`: 缓存命中，返回响应文本
    /// - `Ok(None)`: 缓存未命中或条目已过期
    /// - `Err(anyhow::Error)`: 数据库查询错误
    ///
    /// # 过期检查
    ///
    /// 只返回 `created_at` 时间戳晚于 `当前时间 - TTL` 的条目。
    /// 过期条目会被自动忽略，并在下次写入操作时被清理。
    ///
    /// # 命中统计
    ///
    /// 缓存命中时会自动：
    /// - 更新 `accessed_at` 为当前时间
    /// - 增加 `hit_count` 计数器
    ///
    /// # 平台差异
    ///
    /// - 非 WASM 目标：执行实际的数据库查询
    /// - WASM 目标：始终返回 `Ok(None)`
    ///
    /// # 示例
    ///
    /// ```ignore
    /// let key = ResponseCache::cache_key("gpt-4", None, "Hello");
    /// match cache.get(&key)? {
    ///     Some(response) => {
    ///         println!("缓存命中: {}", response);
    ///     }
    ///     None => {
    ///         println!("缓存未命中，需要调用 LLM");
    ///     }
    /// }
    /// ```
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
            // 更新 accessed_at 为当前时间，并增加 hit_count
            // 这有助于 LRU 驱逐策略识别热门条目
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

    /// WASM 目标平台的空实现 —— 缓存功能不可用。
    ///
    /// 始终返回 `Ok(None)`，表示缓存未命中。
    #[cfg(target_arch = "wasm32")]
    pub fn get(&self, _key: &str) -> Result<Option<String>> {
        Ok(None)
    }

    /// 将响应存入缓存。
    ///
    /// 将 LLM 响应及其元数据存储到缓存数据库中。如果相同键的条目已存在，则替换旧条目。
    /// 写入后会自动执行过期清理和 LRU 驱逐以维护缓存容量。
    ///
    /// # 参数
    ///
    /// - `key`: 由 `cache_key()` 方法生成的缓存键
    /// - `model`: 生成响应的模型名称（用于统计和调试）
    /// - `response`: 要缓存的 LLM 响应文本
    /// - `token_count`: 响应消耗的令牌数量（用于计算节省的令牌数）
    ///
    /// # 返回值
    ///
    /// - `Ok(())`: 缓存写入成功
    /// - `Err(anyhow::Error)`: 数据库操作错误
    ///
    /// # 自动清理机制
    ///
    /// 写入操作后会自动执行以下清理：
    ///
    /// 1. **过期清理**：删除所有 `created_at` 早于 `当前时间 - TTL` 的条目
    /// 2. **LRU 驱逐**：如果条目数超过 `max_entries`，删除最少访问的条目
    ///
    /// # 数据库操作
    ///
    /// 使用 `INSERT OR REPLACE` 语义，确保相同键的重复写入不会产生冲突。
    /// 新条目的 `hit_count` 初始化为 0，`created_at` 和 `accessed_at` 设置为当前时间。
    ///
    /// # 平台差异
    ///
    /// - 非 WASM 目标：执行实际的数据库写入和清理
    /// - WASM 目标：无操作，直接返回成功
    ///
    /// # 示例
    ///
    /// ```ignore
    /// let key = ResponseCache::cache_key("gpt-4", None, "Hello");
    /// let response = "Hello! How can I help you?";
    /// cache.put(&key, "gpt-4", response, 10)?;
    /// ```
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

        // 按最后访问时间驱逐，保持条目数不超过 max_entries。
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

    /// WASM 目标平台的空实现 —— 缓存功能不可用。
    ///
    /// 不执行任何操作，直接返回成功。
    #[cfg(target_arch = "wasm32")]
    pub fn put(&self, _key: &str, _model: &str, _response: &str, _token_count: u32) -> Result<()> {
        Ok(())
    }

    /// 获取缓存统计信息。
    ///
    /// 返回缓存的整体使用统计，包括总条目数、总命中次数和节省的令牌总数。
    /// 这些统计数据可用于监控缓存效果和优化缓存配置。
    ///
    /// # 返回值
    ///
    /// 返回元组 `(total_entries, total_hits, total_tokens_saved)`：
    ///
    /// - `total_entries`: 当前缓存中的总条目数
    /// - `total_hits`: 所有条目的命中次数总和
    /// - `total_tokens_saved`: 节省的令牌总数（`token_count * hit_count` 的总和）
    ///
    /// # 数据库查询
    ///
    /// 执行三个聚合查询：
    /// 1. `COUNT(*)`: 计算总条目数
    /// 2. `SUM(hit_count)`: 计算总命中次数
    /// 3. `SUM(token_count * hit_count)`: 计算节省的令牌总数
    ///
    /// # 平台差异
    ///
    /// - 非 WASM 目标：执行实际的数据库查询
    /// - WASM 目标：返回 `(0, 0, 0)`
    ///
    /// # 示例
    ///
    /// ```ignore
    /// let (entries, hits, tokens_saved) = cache.stats()?;
    /// println!("缓存条目: {}", entries);
    /// println!("总命中次数: {}", hits);
    /// println!("节省令牌: {}", tokens_saved);
    ///
    /// // 计算命中率（需要跟踪总请求数）
    /// let total_requests = 1000;
    /// let hit_rate = hits as f64 / total_requests as f64;
    /// println!("命中率: {:.2}%", hit_rate * 100.0);
    /// ```
    #[cfg(not(target_arch = "wasm32"))]
    pub fn stats(&self) -> Result<(usize, u64, u64)> {
        // 获取数据库连接的互斥锁
        let conn = self.conn.lock();

        // 查询 1：获取总条目数
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM response_cache", [], |row| row.get(0))?;

        // 查询 2：获取总命中次数
        // 使用 COALESCE 处理空表情况，返回 0 而不是 NULL
        let hits: i64 =
            conn.query_row("SELECT COALESCE(SUM(hit_count), 0) FROM response_cache", [], |row| {
                row.get(0)
            })?;

        // 查询 3：计算节省的令牌总数
        // 每个条目节省的令牌数 = token_count * hit_count
        // 使用 COALESCE 处理空表情况
        let tokens_saved: i64 = conn.query_row(
            "SELECT COALESCE(SUM(token_count * hit_count), 0) FROM response_cache",
            [],
            |row| row.get(0),
        )?;

        // 转换类型并返回结果
        // 注意：这里允许有符号到无符号的转换，因为值不应为负
        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
        Ok((count as usize, hits as u64, tokens_saved as u64))
    }

    /// WASM 目标平台的空实现 —— 缓存功能不可用。
    ///
    /// 返回零统计值 `(0, 0, 0)`。
    #[cfg(target_arch = "wasm32")]
    pub fn stats(&self) -> Result<(usize, u64, u64)> {
        Ok((0, 0, 0))
    }

    /// 清空整个缓存。
    ///
    /// 删除缓存中的所有条目，通常用于手动清理缓存或重置缓存状态。
    /// 适用于 `shiju cache clear` 等命令行工具。
    ///
    /// # 返回值
    ///
    /// - `Ok(usize)`: 被删除的条目数量
    /// - `Err(anyhow::Error)`: 数据库操作错误
    ///
    /// # 注意事项
    ///
    /// - 此操作不可逆，所有缓存数据将被永久删除
    /// - 不影响记忆数据库 `brain.db` 中的数据
    /// - 清空后，后续请求将需要重新调用 LLM 并重新建立缓存
    ///
    /// # 平台差异
    ///
    /// - 非 WASM 目标：执行实际的数据库删除操作
    /// - WASM 目标：返回 `Ok(0)`
    ///
    /// # 示例
    ///
    /// ```ignore
    /// // 清空缓存并显示删除的条目数
    /// let deleted = cache.clear()?;
    /// println!("已清空 {} 条缓存记录", deleted);
    ///
    /// // 验证缓存已清空
    /// let (entries, _, _) = cache.stats()?;
    /// assert_eq!(entries, 0);
    /// ```
    #[cfg(not(target_arch = "wasm32"))]
    pub fn clear(&self) -> Result<usize> {
        let conn = self.conn.lock();

        let affected = conn.execute("DELETE FROM response_cache", [])?;
        Ok(affected)
    }

    /// WASM 目标平台的空实现 —— 缓存功能不可用。
    ///
    /// 返回 `Ok(0)`，表示没有删除任何条目。
    #[cfg(target_arch = "wasm32")]
    pub fn clear(&self) -> Result<usize> {
        Ok(0)
    }
}

// 单元测试模块（仅在非 WASM 目标且测试配置下编译）
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "tests.rs"]
mod tests;
