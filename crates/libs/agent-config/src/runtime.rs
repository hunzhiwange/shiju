//! # 配置管理模块
//!
//! 本模块负责 Agent 运行时配置的加载、合并、更新和持久化。
//!
//! ## 主要功能
//!
//! - **配置加载与初始化**：从文件系统加载配置，若不存在则创建默认配置
//! - **配置合并**：支持 JSON 格式的增量更新与深度合并
//! - **Provider 管理**：全局 Provider 的添加、删除和更新
//! - **插件去重**：基于名称的插件列表去重逻辑
//!
//! ## 子模块
//!
//! - `schema`：配置数据结构定义（Config 等）
//! - `traits`：配置相关 trait 定义
//!
//! ## 使用示例
//!
//! ```rust
//! use app::agent::config;
//!
//! // 获取当前配置
//! let config = config::get().await;
//!
//! // 更新配置
//! let patch = json!({"model": "gpt-4"});
//! config::update(patch).await?;
//! ```

#[cfg(not(target_arch = "wasm32"))]
use secret_store::gateway_skey_store::GatewaySkeyReplacement;
#[cfg(not(target_arch = "wasm32"))]
use secret_store::gateway_skey_store::GatewaySkeyStore;
use storage_types as storage;
use agent_log as log;
#[cfg(not(target_arch = "wasm32"))]
use agent_database::GlobalDatabase;
use serde_json::{Map, Value};
#[cfg(test)]
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use vw_api_transport::id::TenantScope;

use crate::runtime_schema as schema;
pub use schema::*;
#[cfg(not(target_arch = "wasm32"))]
pub use crate::store::SystemConfigStore;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "store_tests.rs"]
mod store_tests;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
#[cfg(test)]
#[path = "traits_tests.rs"]
mod traits_tests;
#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;

#[cfg(not(target_arch = "wasm32"))]
fn gateway_skey_store() -> Result<GatewaySkeyStore, Error> {
    let home = crate::runtime_home::config_home()
        .map_err(|error| Error::Invalid(error.to_string()))?;
    let database =
        GlobalDatabase::for_home(home).map_err(|error| Error::Invalid(error.to_string()))?;
    GatewaySkeyStore::new(database).map_err(|error| Error::Invalid(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
fn hydrate_gateway_skeys_from_store(
    config: &mut Config,
    tenant: &TenantScope,
    store: &GatewaySkeyStore,
) -> Result<(), Error> {
    config.gateway.skeys = store.load(tenant).map_err(|error| Error::Invalid(error.to_string()))?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn load_gateway_skeys_for_tenant(
    tenant: &TenantScope,
) -> Result<Vec<config_gateway::GatewaySkey>, Error> {
    let tenant = tenant.clone();
    let load = move || {
        gateway_skey_store()?.load(&tenant).map_err(|error| Error::Invalid(error.to_string()))
    };
    #[cfg(any(test, feature = "test-support"))]
    let load = agent_database::inherit_test_database_context(load);
    tokio::task::spawn_blocking(load)
        .await
        .map_err(|error| Error::Invalid(format!("join gateway skey load task: {error}")))?
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn replace_gateway_skeys_for_tenant(
    tenant: &TenantScope,
    skeys: &[config_gateway::GatewaySkey],
) -> Result<(), Error> {
    let tenant = tenant.clone();
    let skeys = skeys.to_vec();
    tokio::task::spawn_blocking(move || {
        gateway_skey_store()?
            .replace_all(&tenant, &skeys)
            .map_err(|error| Error::Invalid(error.to_string()))
    })
    .await
    .map_err(|error| Error::Invalid(format!("join gateway skey replacement task: {error}")))?
}

fn take_gateway_skeys_from_patch(
    patch: &mut Value,
) -> Result<Option<Vec<config_gateway::GatewaySkey>>, Error> {
    let Some(gateway) = patch.get_mut("gateway").and_then(Value::as_object_mut) else {
        return Ok(None);
    };
    let Some(skeys_value) = gateway.remove("skeys") else {
        return Ok(None);
    };
    let skeys = serde_json::from_value::<Vec<config_gateway::GatewaySkey>>(skeys_value)
        .map_err(Error::Json)?;
    Ok(Some(skeys))
}

/// 配置模块专用日志记录器
///
/// 使用 `service: "config"` 标签，便于在日志中识别配置相关操作
static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("config".to_string()));
        m
    }))
});

/// 配置操作错误类型
///
/// 封装配置加载、解析、存储过程中可能出现的各类错误
#[derive(Debug)]
pub enum Error {
    /// I/O 错误：文件读取、写入、权限等问题
    Io(std::io::Error),
    /// JSON 解析/序列化错误
    Json(serde_json::Error),
    /// YAML 解析/序列化错误
    Yaml(serde_yaml::Error),
    /// 存储层错误
    Storage(storage::Error),
    /// 配置验证失败或格式无效
    Invalid(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{}", e),
            Error::Json(e) => write!(f, "{}", e),
            Error::Yaml(e) => write!(f, "{}", e),
            Error::Storage(e) => write!(f, "{}", e),
            Error::Invalid(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Error::Io(value)
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Error::Json(value)
    }
}

impl From<serde_yaml::Error> for Error {
    fn from(value: serde_yaml::Error) -> Self {
        Error::Yaml(value)
    }
}

impl From<storage::Error> for Error {
    fn from(value: storage::Error) -> Self {
        Error::Storage(value)
    }
}

/// 配置状态容器
///
/// 保存运行时配置快照及相关元数据
#[derive(Debug, Clone, Default)]
pub struct State {
    /// 配置内容的 JSON 表示
    pub config: Value,
    /// 配置文件搜索路径列表
    pub directories: Vec<String>,
}

/// 插件列表去重
///
/// 基于插件名称去除重复项，保留最后一次出现的配置
///
/// # 参数
///
/// - `plugins`: 插件规格字符串列表（可能包含版本号或路径）
///
/// # 返回
///
/// 去重后的插件列表，保持原有顺序（最后出现的优先）
///
/// # 示例
///
/// ```ignore
/// let plugins = vec![
///     "foo@1.0".to_string(),
///     "bar@2.0".to_string(),
///     "foo@3.0".to_string(), // 重复，将保留此版本
/// ];
/// let deduped = deduplicate_plugins(plugins);
/// // 结果: ["bar@2.0", "foo@3.0"]
/// ```
#[cfg(test)]
fn deduplicate_plugins(plugins: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let mut out = Vec::new();
    // 逆序遍历，使最后出现的配置优先
    for spec in plugins.into_iter().rev() {
        let name = plugin_name(&spec);
        // 只有首次出现的名称会被保留
        if seen.insert(name) {
            out.push(spec);
        }
    }
    // 恢复原有顺序
    out.reverse();
    out
}

/// 从插件规格字符串中提取插件名称
///
/// 支持多种格式：
/// - `file:///path/to/plugin.wasm` → 提取文件名（不含扩展名）
/// - `package@version` → 提取包名
/// - `package` → 直接返回
///
/// # 参数
///
/// - `spec`: 插件规格字符串
///
/// # 返回
///
/// 插件名称字符串
///
/// # 示例
///
/// ```ignore
/// assert_eq!(plugin_name("foo@1.0"), "foo");
/// assert_eq!(plugin_name("file:///plugins/my-plugin.wasm"), "my-plugin");
/// assert_eq!(plugin_name("simple"), "simple");
/// ```
#[cfg(test)]
fn plugin_name(spec: &str) -> String {
    // 处理文件路径格式：file:///path/to/plugin.wasm
    if let Some(rest) = spec.strip_prefix("file://") {
        let p = rest.trim_start_matches('/');
        let path = Path::new("/").join(p);
        // 提取文件名（去除扩展名）
        return path.file_stem().and_then(|s| s.to_str()).unwrap_or(spec).to_string();
    }
    // 处理版本化格式：package@version
    let last_at = spec.rfind('@');
    if let Some(i) = last_at
        && i > 0 {
            // 返回 @ 符号之前的部分
            return spec[..i].to_string();
        }
    // 无特殊格式，直接返回原字符串
    spec.to_string()
}

/// 深度合并两个 JSON 值
///
/// 将 `patch` 中的内容合并到 `target` 中，支持：
/// - 对象的递归合并
/// - null 值表示删除字段
/// - 非对象值的直接覆盖
///
/// # 参数
///
/// - `target`: 目标 JSON 值（将被修改）
/// - `patch`: 补丁 JSON 值
///
/// # 合并规则
///
/// 1. 如果两者都是对象，递归合并每个字段
/// 2. 如果 patch 值为 null，删除 target 中对应的字段
/// 3. 其他情况，用 patch 值覆盖 target 值
///
/// # 示例
///
/// ```ignore
/// let mut target = json!({"a": 1, "b": {"c": 2}});
/// let patch = json!({"b": {"d": 3}, "e": 4});
/// merge_json_value(&mut target, patch);
/// // target = {"a": 1, "b": {"c": 2, "d": 3}, "e": 4}
/// ```
fn merge_json_value(target: &mut Value, patch: Value) {
    match (target, patch) {
        (Value::Object(target_obj), Value::Object(patch_obj)) => {
            for (key, patch_value) in patch_obj {
                // null 值表示删除字段
                if patch_value.is_null() {
                    target_obj.remove(&key);
                    continue;
                }

                // 如果字段已存在，递归合并；否则直接插入
                if let Some(current) = target_obj.get_mut(&key) {
                    merge_json_value(current, patch_value);
                } else {
                    target_obj.insert(key, patch_value);
                }
            }
        }
        // 非对象类型：直接覆盖
        (target_value, patch_value) => {
            *target_value = patch_value;
        }
    }
}

/// 获取当前配置
///
/// 尝试加载配置，如果失败则返回默认配置并记录错误日志
///
/// # 返回
///
/// 当前配置实例（加载失败时为默认配置）
///
/// # 示例
///
/// ```ignore
/// let config = config::get().await;
/// println!("Current model: {}", config.model);
/// ```
pub async fn get() -> Config {
    match get_global_for_tenant(&TenantScope::default()).await {
        Ok(config) => config,
        Err(err) => {
            LOGGER.info(
                "load_failed",
                Some({
                    let mut m = Map::new();
                    m.insert("error".to_string(), Value::String(err.to_string()));
                    m
                }),
            );
            Config::default()
        }
    }
}

pub async fn get_global_for_tenant(tenant: &TenantScope) -> Result<Config, Error> {
    let mut config = schema::load_or_init_config_for_tenant(tenant, None)
        .await
        .map_err(|error| Error::Invalid(error.to_string()))?;
    config.gateway.skeys = load_gateway_skeys_for_tenant(tenant).await?;
    Ok(config)
}

pub async fn get_global_for_tenant_without_env(
    tenant: &TenantScope,
) -> Result<Config, Error> {
    schema::load_or_init_config_for_tenant_without_env(tenant, None)
        .await
        .map_err(|error| Error::Invalid(error.to_string()))
}

/// 加载指定租户基础配置与项目数据库覆盖合并后的有效配置。
pub async fn get_project_for_tenant(
    tenant: &TenantScope,
    project_root: &Path,
) -> Result<Config, Error> {
    schema::load_or_init_config_for_tenant(tenant, Some(project_root))
        .await
        .map_err(|error| Error::Invalid(error.to_string()))
}

/// 加载本地租户基础配置与项目数据库覆盖合并后的有效配置。
pub async fn get_project(project_root: &Path) -> Result<Config, Error> {
    get_project_for_tenant(&TenantScope::default(), project_root).await
}

pub async fn get_project_without_env(project_root: &Path) -> Result<Config, Error> {
    schema::load_or_init_config_for_tenant_without_env(&TenantScope::default(), Some(project_root))
        .await
        .map_err(|error| Error::Invalid(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_project_blocking(project_root: &Path) -> Result<Config, Error> {
    match tokio::runtime::Handle::try_current() {
        Ok(_) => std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(1)
                        .enable_all()
                        .build()
                        .map_err(|error| {
                            Error::Invalid(format!("failed to build runtime: {error}"))
                        })?
                        .block_on(get_project(project_root))
                })
                .join()
                .unwrap_or_else(|_| Err(Error::Invalid("runtime worker panicked".into())))
        }),
        Err(_) => match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime.block_on(get_project(project_root)),
            Err(error) => Err(Error::Invalid(format!("failed to build runtime: {error}"))),
        },
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_project_without_env_blocking(project_root: &Path) -> Result<Config, Error> {
    match tokio::runtime::Handle::try_current() {
        Ok(_) => std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(1)
                        .enable_all()
                        .build()
                        .map_err(|error| {
                            Error::Invalid(format!("failed to build runtime: {error}"))
                        })?
                        .block_on(get_project_without_env(project_root))
                })
                .join()
                .unwrap_or_else(|_| Err(Error::Invalid("runtime worker panicked".into())))
        }),
        Err(_) => match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime.block_on(get_project_without_env(project_root)),
            Err(error) => Err(Error::Invalid(format!("failed to build runtime: {error}"))),
        },
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_blocking() -> Config {
    match tokio::runtime::Handle::try_current() {
        Ok(_) => std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(1)
                        .enable_all()
                        .build()
                        .map(|runtime| runtime.block_on(get()))
                        .unwrap_or_default()
                })
                .join()
                .unwrap_or_default()
        }),
        Err(_) => match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime.block_on(get()),
            Err(_) => Config::default(),
        },
    }
}

pub async fn load_from_path_without_env(
    config_path: &Path,
    workspace_dir: PathBuf,
) -> Result<Config, Error> {
    let vibewindow_dir = config_path
        .parent()
        .ok_or_else(|| Error::Invalid("config path must have a parent directory".to_string()))?;

    if let Some(config) = schema::config_load::load_config_from_json_root(
        config_path,
        workspace_dir.clone(),
        vibewindow_dir,
        schema::workspace::ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .map_err(|error| Error::Invalid(error.to_string()))?
    {
        return Ok(config);
    }

    schema::config_load::load_config_from_toml_path(
        config_path,
        workspace_dir,
        vibewindow_dir,
        schema::workspace::ConfigResolutionSource::DefaultConfigDir,
    )
    .await
    .map_err(|error| Error::Invalid(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_from_path_without_env_blocking(
    config_path: &Path,
    workspace_dir: PathBuf,
) -> Result<Config, Error> {
    match tokio::runtime::Handle::try_current() {
        Ok(_) => std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(1)
                        .enable_all()
                        .build()
                        .map_err(|error| {
                            Error::Invalid(format!("failed to build runtime: {error}"))
                        })?
                        .block_on(load_from_path_without_env(config_path, workspace_dir))
                })
                .join()
                .unwrap_or_else(|_| Err(Error::Invalid("runtime worker panicked".into())))
        }),
        Err(_) => match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime.block_on(load_from_path_without_env(config_path, workspace_dir)),
            Err(error) => Err(Error::Invalid(format!("failed to build runtime: {error}"))),
        },
    }
}

/// 删除全局 Provider 配置
///
/// 从全局配置中移除指定的 Provider，并保存更新后的配置
///
/// # 参数
///
/// - `provider_id`: Provider 标识符（不能为空）
///
/// # 返回
///
/// - `Ok(())`: 删除成功
/// - `Err(Error)`: 删除失败（provider_id 为空、配置加载失败或保存失败）
///
/// # 错误
///
/// - `Error::Invalid`: provider_id 为空字符串
/// - `Error::Invalid`: 配置加载或保存失败
///
/// # 示例
///
/// ```ignore
/// config::remove_global_provider("openai").await?;
/// ```
pub async fn remove_global_provider(provider_id: &str) -> Result<(), Error> {
    let provider_id = provider_id.trim();
    // 验证 provider_id 不为空
    if provider_id.is_empty() {
        return Err(Error::Invalid("provider_id must not be empty".to_string()));
    }

    let mut config = load_or_init_config().await.map_err(|e| Error::Invalid(e.to_string()))?;
    config.providers.remove(provider_id);
    save_config(&config).await.map_err(|e| Error::Invalid(e.to_string()))
}

#[cfg(any(test, feature = "test-support"))]
tokio::task_local! {
    pub static GLOBAL_CONFIG_PATCH_READ_BARRIER: std::sync::Arc<tokio::sync::Barrier>;
}

/// 更新全局配置（增量合并）
///
/// 将补丁配置深度合并到当前配置中，验证后保存
///
/// # 参数
///
/// - `patch`: JSON 对象形式的配置补丁
///
/// # 返回
///
/// - `Ok(())`: 更新成功
/// - `Err(Error)`: 更新失败
///
/// # 错误
///
/// - `Error::Invalid`: patch 不是 JSON 对象
/// - `Error::Json`: JSON 序列化/反序列化失败
/// - `Error::Invalid`: 配置验证失败或保存失败
///
/// # 合并规则
///
/// 使用 `merge_json_value` 进行深度合并：
/// - 对象递归合并
/// - null 值删除对应字段
/// - 其他值直接覆盖
///
/// # 保留字段
///
/// `workspace_dir` 和 `config_path` 字段不会被 patch 覆盖
///
/// # 示例
///
/// ```ignore
/// let patch = json!({
///     "model": "gpt-4",
///     "temperature": 0.7
/// });
/// config::update_global(patch).await?;
/// ```
pub async fn update_global_for_tenant(tenant: &TenantScope, patch: Value) -> Result<(), Error> {
    update_global_for_tenant_checked(tenant, patch, async |_, _| Ok(())).await
}

/// Validate each merged candidate against the same snapshot used for the compare-and-swap.
pub async fn update_global_for_tenant_checked(
    tenant: &TenantScope,
    mut patch: Value,
    check: impl AsyncFn(&Config, &Config) -> Result<(), Error>,
) -> Result<(), Error> {
    // 验证 patch 必须是对象
    if !patch.is_object() {
        return Err(Error::Invalid("config patch must be a JSON object".to_string()));
    }

    schema::validate_agent_profile_patch(&patch)
        .map_err(|error| Error::Invalid(error.to_string()))?;
    let gateway_skeys = take_gateway_skeys_from_patch(&mut patch)?;

    #[cfg(not(target_arch = "wasm32"))]
    {
        let skeys = gateway_skeys
            .as_deref()
            .map(GatewaySkeyReplacement::new)
            .transpose()
            .map_err(|error| Error::Invalid(error.to_string()))?
            .map(std::sync::Arc::new);
        let source = schema::TenantConfigSource::open(None)
            .await
            .map_err(|error| Error::Invalid(error.to_string()))?;
        let read_snapshot = || async {
            source.read_for_patch(tenant).await.map_err(|error| Error::Invalid(error.to_string()))
        };
        let mut snapshot = read_snapshot().await?;
        #[cfg(any(test, feature = "test-support"))]
        if let Ok(barrier) = GLOBAL_CONFIG_PATCH_READ_BARRIER.try_with(std::sync::Arc::clone) {
            barrier.wait().await;
        }

        const MAX_ATTEMPTS: usize = 8;
        for attempt in 1..=MAX_ATTEMPTS {
            let (mut current, expected) = snapshot;
            current.gateway.skeys = load_gateway_skeys_for_tenant(tenant).await?;
            let next = merge_global_config_patch(&current, patch.clone())?;
            check(&current, &next).await?;
            let payload = schema::encode_config_for_storage(&next)
                .map_err(|error| Error::Invalid(error.to_string()))?;
            let store = source.store.clone();
            let write_tenant = tenant.clone();
            let write_skeys = skeys.clone();
            let written = tokio::task::spawn_blocking(move || {
                store.compare_and_swap(
                    &write_tenant,
                    expected.as_deref(),
                    &payload,
                    write_skeys.as_deref(),
                )
            })
            .await
            .map_err(|error| Error::Invalid(format!("join system config write task: {error}")))?
            .map_err(|error| Error::Invalid(error.to_string()))?;
            if written {
                return Ok(());
            }
            if attempt == MAX_ATTEMPTS {
                break;
            }
            snapshot = read_snapshot().await?;
        }
        Err(Error::Invalid("tenant system config changed concurrently; retry the patch".into()))
    }

    #[cfg(target_arch = "wasm32")]
    {
        let current = get_global_for_tenant(tenant).await?;
        let mut next = merge_global_config_patch(&current, patch)?;
        check(&current, &next).await?;
        if let Some(skeys) = gateway_skeys {
            replace_gateway_skeys_for_tenant(tenant, &skeys).await?;
            next.gateway.skeys = load_gateway_skeys_for_tenant(tenant).await?;
        }
        validate_config(&next).map_err(|error| Error::Invalid(error.to_string()))?;
        schema::save_config_for_tenant(&next, tenant)
            .await
            .map_err(|error| Error::Invalid(error.to_string()))
    }
}

fn merge_global_config_patch(current: &Config, mut patch: Value) -> Result<Config, Error> {
    // Apply the append to the latest snapshot on every compare-and-swap attempt.
    if let Some(server) = patch.as_object_mut().and_then(|patch| patch.remove("mcpServerToAdd")) {
        let name = server.get("name").and_then(Value::as_str).map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| Error::Invalid("mcpServerToAdd requires a server name".into()))?;
        if patch.get("mcpServers").is_some() {
            return Err(Error::Invalid("mcpServerToAdd cannot accompany mcpServers".into()));
        }
        let mut servers = current.mcp_servers.clone();
        match servers.iter().find(|entry| entry["name"].as_str().map(str::trim) == Some(name)) {
            Some(entry) if entry == &server => {}
            Some(_) => return Err(Error::Invalid("An MCP server with this name already exists".into())),
            None => servers.push(server),
        }
        patch["mcpServers"] = Value::Array(servers);
    }
    // Compare the previous entry on every retry so an installer cannot overwrite a concurrent edit.
    if let Some(change) = patch.as_object_mut().and_then(|patch| patch.remove("mcpServerToReplace")) {
        let previous = &change["previous"];
        let replacement = &change["replacement"];
        let name = previous.get("name").and_then(Value::as_str).map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| Error::Invalid("mcpServerToReplace requires a server name".into()))?;
        if replacement.get("name").and_then(Value::as_str).map(str::trim) != Some(name)
            || patch.get("mcpServers").is_some()
        {
            return Err(Error::Invalid("Invalid MCP server replacement".into()));
        }
        let mut servers = current.mcp_servers.clone();
        let entry = servers.iter_mut()
            .find(|entry| entry["name"].as_str().map(str::trim) == Some(name))
            .ok_or_else(|| Error::Invalid("MCP server was removed during installation".into()))?;
        if &*entry != previous && &*entry != replacement {
            return Err(Error::Invalid("MCP server changed during installation".into()));
        }
        *entry = replacement.clone();
        patch["mcpServers"] = Value::Array(servers);
    }
    schema::seed_agent_profile_patch(current, &mut patch)
        .map_err(|error| Error::Invalid(error.to_string()))?;
    // 将配置转换为 JSON 值
    let mut merged = serde_json::to_value(current).map_err(Error::Json)?;
    // 深度合并补丁
    merge_json_value(&mut merged, patch);

    // 反序列化回 Config 结构
    let mut next = serde_json::from_value::<Config>(merged).map_err(Error::Json)?;
    schema::restore_masked_channel_credentials(&mut next.channels_config, &current.channels_config);
    // Prune cleared names and deleted instances in the same tenant config update.
    let channels = &mut next.channels_config;
    let instances = &channels.wecom_instances;
    channels.wecom_cron_display_names.retain(|id, name| {
        !name.trim().is_empty()
            && schema::WeComConfig::is_cron_instance(id)
            && instances.iter().any(|instance| &instance.id == id)
    });
    validate_config_update(current, &next)?;
    // 保留路径字段（不被 patch 覆盖）
    next.workspace_dir = current.workspace_dir.clone();
    next.config_path = current.config_path.clone();
    validate_config(&next).map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(next)
}

/// Preserve the IDs of installed built-in MCP servers across config updates.
pub fn validate_config_update(current: &Config, next: &Config) -> Result<(), Error> {
    crate::schema::config_validate::validate_builtin_mcp_servers_retained(
        &current.mcp_servers,
        &next.mcp_servers,
    )
    .map_err(|error| Error::Invalid(error.to_string()))
}

pub async fn update_global(patch: Value) -> Result<(), Error> {
    update_global_for_tenant(&TenantScope::default(), patch).await
}

/// 将补丁写入指定租户的项目配置数据库记录。
pub async fn update_project_for_tenant(
    tenant: &TenantScope,
    project_root: &Path,
    patch: Value,
) -> Result<Config, Error> {
    if patch.get("agents").is_some() {
        return Err(Error::Invalid(
            "agents are global; update tenant global config instead".into(),
        ));
    }
    schema::update_project_config_for_tenant(tenant, project_root, patch)
        .await
        .map_err(|error| Error::Invalid(error.to_string()))
}

/// 将补丁写入本地租户的项目配置数据库记录。
pub async fn update_project(project_root: &Path, patch: Value) -> Result<Config, Error> {
    update_project_for_tenant(&TenantScope::default(), project_root, patch).await
}

/// 仅把两个项目配置快照之间的差异写入项目配置数据库。
pub async fn update_project_from_configs(
    project_root: &Path,
    before: &Config,
    after: &Config,
) -> Result<Config, Error> {
    schema::update_project_config_from_configs(project_root, before, after)
        .await
        .map_err(|error| Error::Invalid(error.to_string()))
}

/// 更新配置（update_global 的别名）
///
/// # 参数
///
/// - `patch`: JSON 对象形式的配置补丁
///
/// # 返回
///
/// - `Ok(())`: 更新成功
/// - `Err(Error)`: 更新失败
///
/// # 示例
///
/// ```ignore
/// config::update(json!({"model": "claude-3"})).await?;
/// ```
pub async fn update(patch: Value) -> Result<(), Error> {
    update_global(patch).await
}

/// 获取全局配置（get 的别名）
///
/// # 返回
///
/// 当前配置实例
///
/// # 示例
///
/// ```ignore
/// let config = config::get_global().await;
/// ```
pub async fn get_global() -> Config {
    get().await
}

/// 获取配置文件搜索目录列表
///
/// 当前为占位实现，返回空列表
///
/// # 返回
///
/// 配置文件搜索路径列表（当前为空）
///
/// # 未来规划
///
/// 将返回按优先级排序的配置目录列表，用于多级配置合并
pub async fn directories() -> Vec<String> {
    Vec::new()
}

#[cfg(target_arch = "wasm32")]
pub async fn load_gateway_skeys_for_tenant(_: &TenantScope) -> Result<Vec<config_gateway::GatewaySkey>, Error> {
    Err(Error::Invalid("Gateway skey storage is not supported in WASM".into()))
}
#[cfg(target_arch = "wasm32")]
pub async fn replace_gateway_skeys_for_tenant(_: &TenantScope, _: &[config_gateway::GatewaySkey]) -> Result<(), Error> {
    Err(Error::Invalid("Gateway skey storage is not supported in WASM".into()))
}
