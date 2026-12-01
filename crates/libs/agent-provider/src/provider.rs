//! Provider 模块 - 模型提供商管理与发现系统
//!
//! 本模块负责 AI 模型提供商的完整生命周期管理，包括：
//! - 从多种来源加载提供商配置（环境变量、配置文件、认证系统）
//! - 管理模型元数据（能力、成本、限制等）
//! - 提供模型查找与智能建议功能
//! - 支持动态配置覆盖与合并
//!
//! ## 核心概念
//!
//! - **Provider（提供商）**: AI 模型服务提供方（如 OpenAI、Anthropic）
//! - **Model（模型）**: 提供商下的具体模型实例
//! - **Capability（能力）**: 模型支持的功能特性
//! - **Cost（成本）**: 模型使用的计费信息
//!
//! ## 使用示例
//!
//! ```rust
//! use agent_provider::provider;
//!
//! // 获取所有可用提供商
//! let providers = provider::list().await;
//!
//! // 获取特定模型
//! let model = provider::get_model("openai", "gpt-4").await?;
//! ```

use super::model_catalog;
use agent_auth as auth;
use agent_config::runtime as config;
use agent_env as env;
use agent_project::instance;
use agent_log as log;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock};
#[cfg(not(target_arch = "wasm32"))]
use provider_model_discovery::{discover_and_merge_provider, is_real_bearer};

pub use model_state::{
    State, as_string_map, builtin_model_limit, default_model_capabilities, from_models_dev_model,
    from_models_dev_provider, normalize_adapter, resolve_model_capabilities, resolve_model_limit,
};
pub use model_types::{
    ApiInfo, Capabilities, CapabilityIO, Info, InterleavedCapability, Model, ModelCost,
    ModelCostCache, ModelCostOver200k, ModelLimit, ModelNotFoundError, ParsedModelRef,
    ProviderSource, default_adapter,
};
pub use model_types::{parse_model, sort};

/// Provider 模块的日志记录器
///
/// 使用延迟初始化模式创建，所有日志都会带上 `service: provider` 标签，
/// 便于在日志系统中过滤和追踪 provider 相关的操作。
static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("provider".to_string()));
        m
    }))
});

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct ConfigFingerprint(u64);

/// 目录读取失败和真实模型缺失是不同的边界，调用者无需匹配错误文字。
#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("模型配置读取失败：{0}")]
    Configuration(#[from] config::Error),
    #[error(transparent)]
    ModelNotFound(#[from] ModelNotFoundError),
    #[error("识矩模型发现失败：{0}")]
    ShijuDiscovery(&'static str),
}

struct CatalogSnapshot {
    fingerprint: ConfigFingerprint,
    filtered: State,
    settings: State,
    defaults: HashMap<String, String>,
}

type CatalogCell = tokio::sync::Mutex<Option<Arc<CatalogSnapshot>>>;

// Provider 能力必须来自当前租户及项目；目录相同的不同租户也不能共用缓存。
fn provider_scope_key() -> String {
    serde_json::to_string(&(
        (host().current_tenant_scope)(),
        instance::directory(),
    ))
    .expect("serializable provider scope")
}

#[cfg(any(test, feature = "test-support"))]
tokio::task_local! {
    pub static CONFIG_READ_BOUNDARY: Arc<dyn Fn() -> agent_project::BoxFuture<()> + Send + Sync>;
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static CONFIG_READ_FAILURES: std::cell::RefCell<std::collections::VecDeque<std::io::ErrorKind>> = const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

/// 只替换不确定的存储读取边界，目录构建及模型查找仍真实执行。
#[cfg(any(test, feature = "test-support"))]
pub fn with_config_read_failures<T>(
    failures: &[std::io::ErrorKind],
    run: impl FnOnce() -> T,
) -> T {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            CONFIG_READ_FAILURES.with(|faults| faults.borrow_mut().clear());
        }
    }
    CONFIG_READ_FAILURES.with(|faults| *faults.borrow_mut() = failures.iter().copied().collect());
    let _reset = Reset;
    run()
}

async fn provider_config() -> Result<config::Config, config::Error> {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(kind) = CONFIG_READ_FAILURES.with(|faults| faults.borrow_mut().pop_front()) {
        return Err(config::Error::Io(std::io::Error::new(kind, "isolated catalog storage read")));
    }
    let tenant = (host().current_tenant_scope)();
    let directory = instance::directory();
    let result = if directory.is_empty() {
        config::get_global_for_tenant(&tenant).await
    } else {
        config::get_project_for_tenant(&tenant, std::path::Path::new(&directory)).await
    };
    #[cfg(any(test, feature = "test-support"))]
    if let Ok(boundary) = CONFIG_READ_BOUNDARY.try_with(Arc::clone) {
        boundary().await;
    }
    result
}

fn instance_state()
-> impl Fn() -> agent_project::BoxFuture<Arc<CatalogCell>> + Send + Sync + 'static {
    agent_project::state::create(
        provider_scope_key,
        "provider_catalog",
        || async { CatalogCell::new(None) },
        None::<fn(Arc<CatalogCell>) -> agent_project::BoxFuture<()>>,
    )
}

async fn catalog_state_with_discovery(
    refresh: bool,
    discover_accounts: bool,
) -> Result<Arc<CatalogSnapshot>, CatalogError> {
    let cell = instance_state()().await;
    // 同作用域从读取到发布串行执行；旧初始化不能覆盖较新的配置快照。
    let mut cached = cell.lock().await;
    let config = provider_config().await?;
    let catalogs = (host().read_catalogs)(config.clone()).await?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    config_fingerprint(&config).hash(&mut hasher);
    for revision in model_catalog::revisions(&catalogs) {
        revision.hash(&mut hasher);
    }
    let fingerprint = ConfigFingerprint(hasher.finish());
    if refresh || cached.as_ref().is_none_or(|state| state.fingerprint != fingerprint) {
        // 指纹和目录构建共用本次读取，失败不会初始化为空目录。
        let mut runtime = load_state_from_config(config, false, refresh, discover_accounts).await?;
        let defaults = model_catalog::project_runtime(&mut runtime, &catalogs);
        let mut settings = State { providers: runtime.providers.clone() };
        model_catalog::project_aliases(&mut settings, &catalogs);
        runtime.providers.retain(|_, provider| {
            provider.models.retain(|_, model| model.status == "active");
            !provider.models.is_empty()
        });
        let snapshot = Arc::new(CatalogSnapshot { fingerprint, filtered: runtime, settings, defaults });
        // A read without discovery must not replace the complete catalog used by chat.
        if discover_accounts {
            *cached = Some(snapshot.clone());
        }
        return Ok(snapshot);
    }
    Ok(cached.as_ref().expect("successful catalog initialization").clone())
}

async fn catalog_state(refresh: bool) -> Result<Arc<CatalogSnapshot>, CatalogError> {
    catalog_state_with_discovery(refresh, true).await
}

/// Read enabled models from the existing snapshot or saved configuration without probing accounts.
pub async fn list_without_account_discovery() -> Result<HashMap<String, Info>, CatalogError> {
    Ok(catalog_state_with_discovery(false, false).await?.filtered.providers.clone())
}

/// 获取当前作用域内已启用的提供商；配置读取失败时返回原始配置错误。
pub async fn list() -> Result<HashMap<String, Info>, CatalogError> {
    Ok(catalog_state(false).await?.filtered.providers.clone())
}

/// 获取包含未启用模型的设置页目录。
pub async fn list_for_settings() -> Result<HashMap<String, Info>, CatalogError> {
    Ok(catalog_state(false).await?.settings.providers.clone())
}

pub async fn settings_provider_list(refresh: bool)
-> Result<(HashMap<String, Info>, HashMap<String, String>), CatalogError> {
    let snapshot = catalog_state(refresh).await?;
    Ok((snapshot.settings.providers.clone(), snapshot.defaults.clone()))
}

/// 撤销当前作用域的目录缓存；等待进行中的初始化结束后再清除。
pub async fn invalidate_cache() {
    *instance_state()().await.lock().await = None;
}

pub fn config_fingerprint(config: &config::Config) -> ConfigFingerprint {
    config_fingerprint_with_shiju_auth(config, auth::get("shiju").as_ref())
}

pub fn config_fingerprint_with_shiju_auth(
    config: &config::Config,
    shiju_auth: Option<&auth::Info>,
) -> ConfigFingerprint {
    let payload = serde_json::to_vec(&config.providers).unwrap_or_default();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    payload.hash(&mut hasher);
    // 登录自动配置只更改认证文件时，也必须撤销已有实例中的模型凭据缓存。
    serde_json::to_vec(&shiju_auth).unwrap_or_default().hash(&mut hasher);
    ConfigFingerprint(hasher.finish())
}

/// 获取指定提供商信息
///
/// # 参数
///
/// - `provider_id`: 提供商 ID
///
/// # 返回值
///
/// 配置加载成功时返回 `Ok(Some(Info))` 或 `Ok(None)`；加载失败返回配置错误。
pub async fn get_provider(provider_id: &str) -> Result<Option<Info>, CatalogError> {
    Ok(catalog_state(false).await?.filtered.providers.get(provider_id).cloned())
}

/// 获取指定模型信息
///
/// 查找并返回指定提供商下的模型信息。如果模型 ID 不存在，
/// 会尝试通过 API ID 匹配（别名查找），并提供相似模型建议。
///
/// # 参数
///
/// - `provider_id`: 提供商 ID
/// - `model_id`: 模型 ID
///
/// # 返回值
///
/// 成功返回 `Ok(Model)`；配置读取失败和模型缺失分别返回 `CatalogError` 的对应变体
///
/// # 错误
///
/// - 提供商不存在时返回错误，并包含相似提供商建议
/// - 模型不存在时返回错误，并包含相似模型建议
pub async fn get_model(provider_id: &str, model_id: &str) -> Result<Model, CatalogError> {
    let snapshot = catalog_state(false).await?;
    let state = &snapshot.filtered;

    // 首先查找提供商
    let Some(provider) = state.providers.get(provider_id) else {
        let suggestions =
            suggest(provider_id, state.providers.keys().map(|s| s.as_str()).collect());
        return Err(ModelNotFoundError {
            provider_id: provider_id.to_string(),
            model_id: model_id.to_string(),
            suggestions,
        }
        .into());
    };

    // 尝试通过模型 ID 查找
    let Some(model) = provider.models.get(model_id).cloned() else {
        // 尝试通过 API ID 别名查找
        let alias_matches =
            provider.models.values().filter(|m| m.api.id == model_id).cloned().collect::<Vec<_>>();

        // 如果只有一个别名匹配，直接返回
        if alias_matches.len() == 1 {
            return Ok(alias_matches[0].clone());
        }

        // 生成建议列表
        let suggestions = if alias_matches.len() > 1 {
            // 多个别名匹配，返回这些模型的 ID
            let mut ids = alias_matches.into_iter().map(|m| m.id).collect::<Vec<_>>();
            ids.sort();
            ids.truncate(3);
            ids
        } else {
            // 无别名匹配，通过字符串相似度建议
            suggest(model_id, provider.models.keys().map(|s| s.as_str()).collect())
        };

        return Err(ModelNotFoundError {
            provider_id: provider_id.to_string(),
            model_id: model_id.to_string(),
            suggestions,
        }
        .into());
    };

    Ok(model)
}

/// 获取默认模型
///
/// 按以下优先级确定默认模型：
/// 1. 配置文件中的 `default_model` 设置
/// 2. 第一个可用提供商的第一个模型（按排序规则）
///
/// # 返回值
///
/// 成功返回 `Ok(ParsedModelRef)`，失败返回错误消息
///
/// # 错误
///
/// - 没有可用提供商时返回 "没有可用的 provider"
/// - 提供商没有模型时返回 "没有可用的模型"
pub async fn default_model() -> Result<ParsedModelRef, String> {
    let cfg = provider_config().await.map_err(|error| error.to_string())?;

    // 优先使用配置中的默认模型
    if let Some(m) = cfg.default_model.as_deref() {
        return Ok(parse_model(m));
    }

    // 回退到第一个可用提供商的第一个模型
    let snapshot = catalog_state(false).await.map_err(|error| error.to_string())?;
    let mut candidates = snapshot.filtered.providers.values().collect::<Vec<_>>();
    candidates.sort_by(|a, b| a.id.cmp(&b.id));

    let Some(p) = candidates.first() else {
        return Err("没有可用的 provider".to_string());
    };

    if let Some(model_id) = snapshot.defaults.get(&p.id) {
        return Ok(ParsedModelRef { provider_id: p.id.clone(), model_id: model_id.clone() });
    }

    let mut models = p.models.values().cloned().collect::<Vec<_>>();
    models = sort(models);

    let Some(m) = models.first() else {
        return Err("没有可用的模型".to_string());
    };

    Ok(ParsedModelRef { provider_id: p.id.clone(), model_id: m.id.clone() })
}

/// 获取指定提供商的小型模型
///
/// 查找适合快速任务的轻量级模型。
/// 会根据提供商类型和模型名称优先级进行匹配。
///
/// # 参数
///
/// - `provider_id`: 提供商 ID
///
/// # 返回值
///
/// 配置加载成功时返回 `Ok(Some(Model))` 或 `Ok(None)`；加载失败返回配置错误。
///
/// # 优先级顺序
///
/// 1. Claude Haiku 系列
/// 2. Gemini Flash 系列
/// 3. GPT Nano 系列
///
/// 对于特定提供商会有调整（如 GitHub Copilot 会优先使用 GPT Mini）
pub async fn get_small_model(provider_id: &str) -> Result<Option<Model>, CatalogError> {
    let snapshot = catalog_state(false).await?;
    let state = &snapshot.filtered;
    let Some(provider) = state.providers.get(provider_id) else { return Ok(None) };

    // 根据提供商类型设置优先级列表
    let mut priority = vec![
        "claude-haiku-4-5",
        "claude-haiku-4.5",
        "3-5-haiku",
        "3.5-haiku",
        "gemini-3-flash",
        "gemini-2.5-flash",
        "gpt-5-nano",
    ];

    // VibeWindow 提供商只使用 GPT Nano
    if provider_id.starts_with("vibewindow") {
        priority = vec!["gpt-5-nano"];
    }

    // GitHub Copilot 提供商优先使用 GPT Mini
    if provider_id.starts_with("github-copilot") {
        priority.insert(0, "gpt-5-mini");
        priority.insert(1, "claude-haiku-4.5");
    }

    // 按优先级查找匹配的模型
    for item in priority {
        for (id, model) in &provider.models {
            if id.contains(item) {
                return Ok(Some(model.clone()));
            }
        }
    }

    Ok(None)
}

pub fn suggest(query: &str, candidates: Vec<&str>) -> Vec<String> {
    let mut scored = candidates
        .into_iter()
        .map(|c| (c, strsim::jaro_winkler(query, c)))
        .filter(|(_, s)| *s > 0.70)
        .collect::<Vec<_>>();

    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    scored.into_iter().take(3).map(|(c, _)| c.to_string()).collect()
}

fn load_provider_overrides(config: config::Config) -> Vec<(String, Value)> {
    config
        .providers
        .into_iter()
        .filter_map(|(provider_id, provider_cfg)| {
            provider_cfg.as_object().map(|obj| (provider_id, Value::Object(obj.clone())))
        })
        .collect()
}

fn unique_provider_api(models: &HashMap<String, Model>) -> Option<(String, String)> {
    let mut api_candidates = models.values().filter_map(|model| {
        let url = model.api.url.trim();
        (!url.is_empty()).then(|| (url.to_string(), model.api.adapter.clone()))
    });
    let first = api_candidates.next()?;
    api_candidates.all(|candidate| candidate == first).then_some(first)
}

#[cfg(any(test, feature = "test-support"))]
pub async fn load_state_impl(apply_enabled_filter: bool) -> State {
    load_state_from_config(
        provider_config().await.expect("test configuration"),
        apply_enabled_filter,
        false,
        true,
    )
    .await
    .expect("discovery errors fall back to the bundled catalog")
}

async fn load_state_from_config(
    config: config::Config,
    apply_enabled_filter: bool,
    refresh: bool,
    discover_accounts: bool,
) -> Result<State, CatalogError> {
    #[cfg(target_arch = "wasm32")]
    let _ = (refresh, discover_accounts);
    // 初始化模型基线数据源
    super::models::init();
    let models_dev = super::models::get().await;

    // 将模型基线数据转换为内部格式
    let mut database = models_dev
        .into_iter()
        .map(|(k, v)| (k, from_models_dev_provider(v)))
        .collect::<HashMap<_, _>>();

    let reasoning_model_ids = model_state::catalog_reasoning_model_ids(&database);

    // 将所有模型初始化为 disabled 状态
    for provider in database.values_mut() {
        for model in provider.models.values_mut() {
            model.status = "disabled".to_string();
        }
    }

    let mut providers: HashMap<String, Info> = HashMap::new();
    let config_providers: Vec<(String, serde_json::Value)> = load_provider_overrides(config);

    // 处理配置文件中的提供商覆盖
    for (provider_id, provider) in config_providers.iter() {
        let existing = database.get(provider_id).cloned();

        // 记录基础数据缺失的情况
        if existing.is_none() {
            LOGGER.debug(
                "provider_base_missing",
                Some({
                    let mut m = Map::new();
                    m.insert("providerID".to_string(), Value::String(provider_id.to_string()));
                    m
                }),
            );
        }

        // 解析提供商名称（优先级：配置 > 基础数据 > ID）
        let name = provider
            .get("name")
            .and_then(Value::as_str)
            .map(|s| s.to_string())
            .or_else(|| existing.as_ref().map(|p| p.name.clone()))
            .unwrap_or_else(|| provider_id.to_string());

        // 解析环境变量列表
        let env_arr = provider
            .get("env")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect::<Vec<_>>())
            .or_else(|| existing.as_ref().map(|p| p.env.clone()))
            .unwrap_or_default();

        // 合并提供商级别选项
        let mut options = existing.as_ref().map(|p| p.options.clone()).unwrap_or_default();
        if let Some(o) = provider.get("options").and_then(Value::as_object) {
            for (k, v) in o {
                options.insert(k.clone(), v.clone());
            }
        }

        // 获取基础模型集合
        let mut models = existing.as_ref().map(|p| p.models.clone()).unwrap_or_default();
        let inherited_api = unique_provider_api(&models);

        // 处理模型级别配置
        if let Some(models_cfg) = provider.get("models").and_then(Value::as_object) {
            for (model_id, model_cfg) in models_cfg {
                // 尝试通过 ID 或别名查找基础模型
                let base = models.get(model_id).cloned().or_else(|| {
                    model_cfg
                        .get("id")
                        .and_then(Value::as_str)
                        .and_then(|id| models.get(id).cloned())
                });

                // 解析 API ID（优先级：配置 > 基础模型 > 模型 ID）
                let api_id = model_cfg
                    .get("id")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string())
                    .or_else(|| base.as_ref().map(|m| m.api.id.clone()))
                    .unwrap_or_else(|| model_id.to_string());

                // 解析 API URL
                let mut api =
                    base.as_ref().map(|model| model.api.clone()).unwrap_or_else(|| ApiInfo {
                        id: api_id.clone(),
                        url: inherited_api.as_ref().map(|(url, _)| url.clone()).unwrap_or_default(),
                        adapter: inherited_api
                            .as_ref()
                            .map(|(_, adapter)| adapter.clone())
                            .unwrap_or_else(default_adapter),
                        protocols: None,
                    });
                if api.id != api_id {
                    api.protocols = None;
                }
                api.id = api_id;

                let status = model_cfg
                    .get("status")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "disabled".to_string());

                // 解析显示名称
                let name = model_cfg
                    .get("name")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string())
                    .or_else(|| base.as_ref().map(|m| m.name.clone()))
                    .unwrap_or_else(|| model_id.to_string());

                // 解析模型家族
                let family = model_cfg
                    .get("family")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string())
                    .or_else(|| base.as_ref().and_then(|m| m.family.clone()));

                // 解析发布日期
                let release_date = model_cfg
                    .get("release_date")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string())
                    .or_else(|| base.as_ref().map(|m| m.release_date.clone()))
                    .unwrap_or_default();

                // 解析自定义请求头
                let headers = model_cfg
                    .get("headers")
                    .map(as_string_map)
                    .or_else(|| base.as_ref().map(|m| m.headers.clone()))
                    .unwrap_or_default();

                // 合并模型级别选项
                let mut options_model =
                    base.as_ref().map(|m| m.options.clone()).unwrap_or_default();
                if let Some(o) = model_cfg.get("options").and_then(Value::as_object) {
                    for (k, v) in o {
                        options_model.insert(k.clone(), v.clone());
                    }
                }

                // 解析限制配置（优先级：配置 > 基础模型 > 内置默认）
                let config_limit = model_cfg.get("limit");
                let configured_context = config_limit
                    .and_then(|limit| limit.get("context"))
                    .and_then(Value::as_u64)
                    .filter(|value| *value > 0);
                let configured_input = config_limit
                    .and_then(|limit| limit.get("input"))
                    .and_then(Value::as_u64)
                    .filter(|value| *value > 0);
                let configured_output =
                    config_limit.and_then(|limit| limit.get("output")).and_then(Value::as_u64);
                let limit = model_state::resolve_model_limit_with_base(
                    configured_context,
                    configured_input,
                    configured_output,
                    base.as_ref().map(|model| &model.limit),
                );

                // 解析能力配置（使用基础模型或默认值）
                let cap = resolve_model_capabilities(
                    model_cfg,
                    base.as_ref().map(|model| &model.capabilities),
                    reasoning_model_ids.contains(&api.id),
                );

                // 解析成本配置（使用基础模型或默认值）
                let cost = base.as_ref().map(|m| m.cost.clone()).unwrap_or(ModelCost {
                    input: 0.0,
                    output: 0.0,
                    cache: ModelCostCache { read: 0.0, write: 0.0 },
                    experimental_over_200k: None,
                });

                // 构建最终模型配置
                let model = Model {
                    id: model_id.to_string(),
                    provider_id: provider_id.to_string(),
                    api,
                    name,
                    family,
                    capabilities: cap,
                    cost,
                    limit,
                    status,
                    options: options_model,
                    headers,
                    release_date,
                    variants: HashMap::new(),
                };
                models.insert(model_id.to_string(), model);
            }
        }

        // 更新数据库中的提供商信息
        for (id, model) in models.iter_mut() {
            let configured =
                provider.get("models").and_then(Value::as_object).and_then(|models| models.get(id));
            model_state::apply_api_overrides(&mut model.api, provider, configured);
        }

        database.insert(
            provider_id.to_string(),
            Info {
                id: provider_id.to_string(),
                name,
                source: ProviderSource::Config,
                env: env_arr,
                key: None,
                options,
                models,
            },
        );
    }

    // 检测环境变量中的认证信息
    let env_vars = env::all();
    for provider in database.values_mut() {
        let key =
            provider.env.iter().filter_map(|k| env_vars.get(k).cloned()).find(|v| !v.is_empty());
        if let Some(k) = key {
            provider.source = ProviderSource::Env;
            // 只有单个环境变量时才存储密钥
            if provider.env.len() == 1 {
                provider.key = Some(k);
            }
        }
    }

    // 集成认证系统的提供商信息
    for (provider_id, info) in auth::all() {
        let (next_source, next_key) = match info {
            auth::Info::Api(api) => (ProviderSource::Api, Some(api.key)),
            auth::Info::Oauth(_) => (ProviderSource::Api, Some(auth::OAUTH_DUMMY_KEY.to_string())),
            auth::Info::Wellknown(_) => {
                (ProviderSource::Api, Some(auth::OAUTH_DUMMY_KEY.to_string()))
            }
        };

        if let Some(p) = database.get_mut(&provider_id) {
            p.source = next_source;
            // 只在当前密钥为空时更新
            if p.key.as_deref().unwrap_or_default().trim().is_empty() {
                p.key = next_key;
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    for (provider_id, provider) in database.iter_mut().filter(|_| discover_accounts) {
        let configured = config_providers
            .iter()
            .find(|(configured_id, _)| configured_id == provider_id)
            .map(|(_, value)| value);
        // Bound deployments use their saved catalog and do not probe legacy remote models.
        if configured.is_some_and(|value| value.get("model_catalog").is_some()) {
            continue;
        }
        let configured_api = configured
            .and_then(|value| value.get("api"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let configured_models = configured
            .and_then(|value| value.get("models"))
            .and_then(Value::as_object);
        let bearer =
            provider.key.as_deref().filter(|key| is_real_bearer(key)).map(str::to_string).or_else(
                || {
                    provider
                        .env
                        .iter()
                        .filter_map(|name| env_vars.get(name))
                        .find(|key| is_real_bearer(key))
                        .cloned()
                },
            );
        let Some(bearer) = bearer else {
            continue;
        };

        if let Err(error) = discover_and_merge_provider(
            provider,
            configured_api.as_deref(),
            configured_models,
            &bearer,
        )
        .await
        {
            if refresh && provider_id == "shiju" {
                return Err(CatalogError::ShijuDiscovery(error.category()));
            }
            LOGGER.debug(
                "remote_model_discovery_failed",
                Some({
                    let mut fields = Map::new();
                    fields.insert("providerID".to_string(), Value::String(provider_id.clone()));
                    fields.insert(
                        "category".to_string(),
                        Value::String(error.category().to_string()),
                    );
                    fields
                }),
            );
        }
    }

    // 构建最终提供商列表，应用过滤器
    for (provider_id, provider) in database.into_iter() {
        let mut provider = provider;

        // 根据参数决定是否过滤 disabled 模型
        if apply_enabled_filter {
            provider.models.retain(|_, m| m.status == "active");
        }

        // 运行时跳过没有模型的提供商；设置页仍需保留，便于后续编辑或发现模型。
        if apply_enabled_filter && provider.models.is_empty() {
            continue;
        }

        providers.insert(provider_id, provider);
    }

    Ok(State { providers })
}

/// 初始化 provider 模块
///
/// 预加载 provider 状态，确保后续访问时数据已就绪。
/// 这是在应用启动时调用的初始化函数。
pub fn init() {
    let _ = instance_state();
}

/// Resolve native search from explicit model metadata and the actual selected request path.
/// Callers must pass the transport path, rather than infer it from a model name.
pub fn resolve_native_search_capabilities(
    model: &Capabilities,
    adapter: &str,
    request_path: &str,
) -> model_types::ProviderCapabilities {
    model_types::ProviderCapabilities {
        native_tool_calling: model.toolcall,
        native_tool_search: model.toolcall
            && model.native_tool_search
            && matches!(adapter.trim(), "openai" | "openai-compatible" | "openai-responses")
            && request_path == "responses",
        vision: model.input.image,
    }
}


/// Host boundaries that still belong to request context and native application storage.
/// Install before using catalog operations; no tenant fallback is introduced here.
pub struct Host {
    pub current_tenant_scope: fn() -> vw_api_transport::id::TenantScope,
    pub read_catalogs: fn(config::Config) -> agent_project::BoxFuture<Result<model_catalog::DeploymentCatalogs, config::Error>>,
}
static HOST: std::sync::OnceLock<Host> = std::sync::OnceLock::new();
pub fn install_host(host: Host) {
    let _ = HOST.get_or_init(|| host);
}
fn host() -> &'static Host {
    HOST.get().expect("provider host must be installed before catalog access")
}

#[cfg(test)]
#[path = "provider_local_tests.rs"]
mod provider_local_tests;
