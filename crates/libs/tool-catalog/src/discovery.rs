//! Authorized tool snapshots and per-turn exposure, independent of registration.

use super::ToolSpec;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};

pub const DEFAULT_SEARCH_LIMIT: usize = 8;
pub const MAX_SEARCH_LIMIT: usize = 32;

/// Built only from the caller's authorized specs, never from the whole registry.
/// Cloning the catalog shares schemas and the fitted index with the same snapshot.
#[derive(Clone)]
pub struct ToolDiscoveryCatalog {
    snapshot: Arc<CatalogSnapshot>,
}

struct CatalogSnapshot {
    specs: BTreeMap<String, Arc<ToolSpec>>,
    documents: Vec<SearchDocument>,
    exact_names: BTreeMap<String, Arc<ToolSpec>>,
    document_frequencies: BTreeMap<String, usize>,
    average_length: f64,
}

// Bounded process-local cache. Only immutable authorized specifications/indexes
// are shared; loaded IDs remain owned by each user turn.
#[derive(Default)]
struct CatalogCache {
    entries: VecDeque<(Vec<u8>, Arc<CatalogSnapshot>)>,
    #[cfg(test)]
    rebuilds: usize,
}

struct SearchDocument {
    id: String,
    terms: BTreeMap<String, usize>,
    length: usize,
}

impl ToolDiscoveryCatalog {
    pub fn new(authorized_specs: Vec<ToolSpec>) -> Self {
        let mut specs = BTreeMap::new();
        for spec in authorized_specs {
            // Preserve the first authorized definition of a stable ID.
            specs.entry(spec.id.clone()).or_insert(spec);
        }
        static CACHE: OnceLock<Mutex<CatalogCache>> = OnceLock::new();
        let mut cache = CACHE
            .get_or_init(|| Mutex::new(CatalogCache::default()))
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        Self::from_cache(specs, &mut cache)
    }

    fn from_cache(specs: BTreeMap<String, ToolSpec>, cache: &mut CatalogCache) -> Self {
        // Exact serialized full specifications form the authorization-directory
        // fingerprint: no hash collision or omitted schema/security field can reuse it.
        let fingerprint = serde_json::to_vec(&specs).expect("tool specs serialize to JSON");
        if let Some(index) = cache.entries.iter().position(|(key, _)| *key == fingerprint) {
            let entry = cache.entries.remove(index).expect("matched cache entry");
            let snapshot = Arc::clone(&entry.1);
            cache.entries.push_back(entry);
            return Self { snapshot };
        }
        let catalog = Self::build(specs);
        #[cfg(test)]
        {
            cache.rebuilds += 1;
        }
        if cache.entries.len() == 8 {
            cache.entries.pop_front();
        }
        cache.entries.push_back((fingerprint, Arc::clone(&catalog.snapshot)));
        catalog
    }

    fn build(specs: BTreeMap<String, ToolSpec>) -> Self {
        let specs: BTreeMap<_, _> =
            specs.into_iter().map(|(id, spec)| (id, Arc::new(spec))).collect();
        let mut documents = Vec::new();
        let mut exact_names = BTreeMap::new();
        let mut document_frequencies = BTreeMap::new();
        for spec in specs.values().filter(|spec| spec.exposure.is_deferred()) {
            let mut terms = BTreeMap::new();
            for field in [
                spec.id.as_str(),
                spec.display_name.as_str(),
                spec.name.as_str(),
                spec.description.as_str(),
                spec.identity.name.as_str(),
                spec.identity.namespace.as_deref().unwrap_or_default(),
            ] {
                for token in tokenize(field) {
                    *terms.entry(token).or_insert(0) += 1;
                }
            }
            if spec.source == vw_api_tools::ToolSource::Builtin {
                for keyword in builtin_keywords(&spec.id).split_whitespace().chain(spec.aliases.iter().map(String::as_str)) {
                    exact_names.entry(keyword.to_lowercase()).or_insert_with(|| Arc::clone(spec));
                    for token in tokenize(keyword) {
                        *terms.entry(token).or_insert(0) += 1;
                    }
                }
            }
            // Stable IDs take precedence over aliases and local search vocabulary.
            exact_names.insert(spec.id.to_lowercase(), Arc::clone(spec));
            let source = match spec.source {
                vw_api_tools::ToolSource::Builtin => "builtin",
                vw_api_tools::ToolSource::Mcp => "mcp",
                vw_api_tools::ToolSource::Client => "client",
            };
            for token in tokenize(source) {
                *terms.entry(token).or_insert(0) += 1;
            }
            let mut budget = 4096;
            append_schema_terms(&spec.input_schema, 0, &mut budget, &mut terms);
            for term in terms.keys() {
                *document_frequencies.entry(term.clone()).or_insert(0) += 1;
            }
            let length = terms.values().sum();
            documents.push(SearchDocument { id: spec.id.clone(), terms, length });
        }
        let total_length: usize = documents.iter().map(|document| document.length).sum();
        let average_length =
            if documents.is_empty() { 1.0 } else { total_length as f64 / documents.len() as f64 };
        Self {
            snapshot: Arc::new(CatalogSnapshot {
                specs,
                documents,
                exact_names,
                document_frequencies,
                average_length,
            }),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn authorized_specs(&self) -> Vec<ToolSpec> {
        self.snapshot.specs.values().map(|spec| spec.as_ref().clone()).collect()
    }

    pub fn has_deferred_tools(&self) -> bool {
        !self.snapshot.documents.is_empty()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.snapshot.specs.contains_key(id)
    }

    pub(crate) fn is_deferred_builtin(&self, id: &str) -> bool {
        self.snapshot.specs.get(id).is_some_and(|spec| {
            spec.source == vw_api_tools::ToolSource::Builtin && spec.exposure.is_deferred()
        })
    }

    /// Only advertise names from this authorized catalog, never schemas or client IDs.
    pub fn deferred_builtin_names(&self) -> Vec<&str> {
        self.snapshot
            .documents
            .iter()
            .map(|document| &self.snapshot.specs[&document.id])
            .filter(|spec| spec.source == vw_api_tools::ToolSource::Builtin)
            .map(|spec| spec.id.as_str())
            .collect()
    }

    /// Authorized namespaces only, without materializing tool schemas.
    pub fn deferred_namespace_names(&self) -> Vec<&str> {
        self.snapshot
            .documents
            .iter()
            .filter_map(|document| self.snapshot.specs[&document.id].identity.namespace.as_deref())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Search only deferred, authorized tools; materialize schemas after ranking.
    pub fn search(
        &self,
        query: &str,
        limit: Option<usize>,
    ) -> anyhow::Result<Vec<ToolSpec>> {
        let limit = limit.unwrap_or(DEFAULT_SEARCH_LIMIT);
        if !(1..=MAX_SEARCH_LIMIT).contains(&limit) {
            anyhow::bail!("limit must be between 1 and {MAX_SEARCH_LIMIT}");
        }
        let query = query.trim().to_lowercase();
        // A list of stable IDs can load several related tools in one round. Keep
        // the requested order and avoid loading other schemas sharing ID tokens.
        let mut seen = BTreeSet::new();
        let exact = query.split([',', '，', '、'])
            .filter_map(|name| self.snapshot.exact_names.get(name.trim()))
            .filter(|spec| seen.insert(spec.id.clone()))
            .take(limit)
            .map(|spec| spec.as_ref().clone())
            .collect::<Vec<_>>();
        if !exact.is_empty() {
            return Ok(exact);
        }

        let mut terms: BTreeSet<_> = tokenize(&query).into_iter().collect();
        if terms.is_empty() {
            anyhow::bail!("query must contain a searchable word or character");
        }
        // Prefer adjacent Chinese characters over isolated matches such as 文 or 件.
        if terms.iter().any(|term| term.chars().count() == 2 && term.chars().all(is_cjk)) {
            terms.retain(|term| !(term.chars().count() == 1 && term.chars().all(is_cjk)));
        }
        let mut ranked = Vec::new();
        for document in &self.snapshot.documents {
            let spec = &self.snapshot.specs[&document.id];
            let exact_name = [&spec.id, &spec.name, &spec.display_name]
                .into_iter()
                .any(|name| name.to_lowercase() == query)
                || spec.identity.name.to_lowercase() == query;
            let score = self.bm25_score(document, &terms);
            if exact_name || score > 0.0 {
                ranked.push((document, exact_name, score));
            }
        }
        ranked.sort_by(|(a, a_exact, a_score), (b, b_exact, b_score)| {
            b_exact
                .cmp(a_exact)
                .then_with(|| b_score.total_cmp(a_score))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(ranked
            .into_iter()
            .take(limit)
            .map(|(document, _, _)| self.snapshot.specs[&document.id].as_ref().clone())
            .collect())
    }

    fn bm25_score(&self, document: &SearchDocument, query: &BTreeSet<String>) -> f64 {
        const K1: f64 = 1.2;
        const B: f64 = 0.75;
        let corpus_size = self.snapshot.documents.len() as f64;
        let length_ratio = document.length as f64 / self.snapshot.average_length;
        query
            .iter()
            .filter_map(|term| {
                let frequency = *document.terms.get(term)? as f64;
                let containing = *self.snapshot.document_frequencies.get(term)? as f64;
                let inverse_frequency =
                    ((corpus_size - containing + 0.5) / (containing + 0.5) + 1.0).ln();
                Some(
                    inverse_frequency * frequency * (K1 + 1.0)
                        / (frequency + K1 * (1.0 - B + B * length_ratio)),
                )
            })
            .sum()
    }

    /// Intersect loaded IDs with this snapshot on every request. If search is
    /// denied, expose only authorized tools that allow model calls.
    pub fn exposed_specs(
        &self,
        state: &ToolExposureState,
        search_enabled: bool,
    ) -> Vec<ToolSpec> {
        self.snapshot
            .specs
            .values()
            .filter(|spec| {
                spec.exposure.is_direct()
                    || (spec.exposure.is_deferred()
                        && (!search_enabled || state.loaded_ids.contains(&spec.id)))
            })
            .map(|spec| spec.as_ref().clone())
            .collect()
    }
}

/// Runtime-owned loaded IDs. Search results may update this after success;
/// model output and persisted history must never supply these IDs directly.
#[derive(Clone, Default)]
pub struct ToolExposureState {
    loaded_ids: BTreeSet<String>,
}

impl ToolExposureState {
    pub fn record_loaded<'a>(
        &mut self,
        catalog: &ToolDiscoveryCatalog,
        ids: impl IntoIterator<Item = &'a str>,
    ) {
        self.retain_authorized(catalog);
        self.loaded_ids.extend(
            ids.into_iter()
                .filter(|id| {
                    catalog.snapshot.specs.get(*id).is_some_and(|spec| spec.exposure.is_deferred())
                })
                .map(str::to_owned),
        );
    }

    pub fn retain_authorized(&mut self, catalog: &ToolDiscoveryCatalog) {
        self.loaded_ids.retain(|id| {
            catalog.snapshot.specs.get(id).is_some_and(|spec| spec.exposure.is_deferred())
        });
    }
}

// Walk schema-bearing keywords only; never follow references or index defaults,
// examples, arbitrary extension payloads, or an unbounded recursive structure.
fn append_schema_terms(
    schema: &serde_json::Value,
    depth: usize,
    budget: &mut usize,
    terms: &mut BTreeMap<String, usize>,
) {
    if *budget == 0 {
        return;
    }
    *budget -= 1;
    if depth >= 16 {
        return;
    }
    let mut add = |text: &str| {
        // Bound text before tokenization, including non-ASCII descriptions.
        let text: String = text.chars().take(4096).collect();
        for token in tokenize(&text) {
            *terms.entry(token).or_insert(0) += 1;
        }
    };
    for key in ["title", "description"] {
        if let Some(text) = schema.get(key).and_then(serde_json::Value::as_str) {
            add(text);
        }
    }
    for key in ["properties", "$defs", "definitions", "patternProperties"] {
        if let Some(properties) = schema.get(key).and_then(serde_json::Value::as_object) {
            for (name, child) in properties {
                if *budget == 0 {
                    break;
                }
                for token in tokenize(&name.chars().take(4096).collect::<String>()) {
                    *terms.entry(token).or_insert(0) += 1;
                }
                append_schema_terms(child, depth + 1, budget, terms);
            }
        }
    }
    for key in ["items", "additionalProperties", "contains", "not", "if", "then", "else"] {
        if let Some(child) = schema.get(key) {
            if let Some(children) = child.as_array() {
                for child in children {
                    if *budget == 0 {
                        break;
                    }
                    append_schema_terms(child, depth + 1, budget, terms);
                }
            } else {
                append_schema_terms(child, depth + 1, budget, terms);
            }
        }
    }
    for key in ["anyOf", "allOf", "oneOf", "prefixItems"] {
        if let Some(children) = schema.get(key).and_then(serde_json::Value::as_array) {
            for child in children {
                if *budget == 0 {
                    break;
                }
                append_schema_terms(child, depth + 1, budget, terms);
            }
        }
    }
}

// Search vocabulary only. These terms never become aliases for execution or authorization.
fn builtin_keywords(id: &str) -> &'static str {
    match id {
        "WebSearch" | "web_search_tool" | "web_search" | "websearch" => "联网搜索 搜索网页 网络搜索 网上搜索 搜索资料",
        "WebFetch" | "web_fetch" | "webfetch" => "抓取网页 读取网页 获取网页 网页正文",
        "Browser" | "browser" => "浏览器 浏览网页 网页交互 浏览器自动化",
        "BrowserOpen" | "browser_open" => "打开浏览器 打开链接 打开网页",
        "http_request" => "网络请求 接口请求 发送请求 调用接口",
        "computer_control" => "电脑控制 操作电脑 操作桌面 键盘鼠标 控制电脑",
        "media_submit" => "生成图片 生成视频 编辑图片 图片生成 视频生成",
        "media_status" => "媒体任务状态 生成进度",
        "schedule" => "安排任务 任务调度",
        "cron_add" => "创建定时任务 新建定时任务 设置提醒",
        "cron_list" => "查看定时任务 列出定时任务 定时任务列表",
        "cron_preview" => "预览定时任务 预览执行时间",
        "cron_update" => "修改定时任务 更新定时任务",
        "cron_remove" => "删除定时任务 取消定时任务",
        "cron_run" => "执行定时任务 立即运行",
        "cron_runs" => "定时任务历史 运行记录",
        "bash" => "执行命令 终端命令 命令行",
        "bash_wait" => "等待命令 命令输出",
        "bash_cancel" => "取消命令 停止命令",
        "apply_patch" => "应用补丁 打补丁",
        "AgentTool" => "委派任务 子智能体 子代理",
        "skill" => "加载技能 调用技能",
        "AskUserQuestion" => "询问用户 提问",
        "TodoRead" => "查看待办 读取待办",
        "TodoWrite" => "更新待办 记录待办",
        "glob" => "查找文件 文件名 文件路径 路径匹配 通配符 目录列表",
        "grep" => "搜索代码 内容搜索 文本搜索 搜索文件内容 正则匹配",
        "file_edit" => "编辑文件 修改文件 替换文本 局部修改",
        "file_write" => "写入文件 新建文件 创建文件 覆盖文件",
        "create_thread" => "创建线程 新建会话 创建对话",
        "fork_thread" => "分叉线程 复制会话 派生对话",
        "list_threads" => "列出线程 会话列表 对话列表",
        "read_thread" => "读取线程 查看会话 对话历史",
        "wait_threads" => "等待线程 等待会话",
        "send_message_to_thread" => "发送消息 给线程发消息 会话追问",
        "set_thread_title" => "修改标题 重命名线程 会话改名",
        "set_thread_archived" => "归档线程 取消归档 恢复会话",
        "set_thread_pinned" => "置顶线程 取消置顶 固定会话",
        "read_task_board" => "查看任务板 读取任务看板 任务列表",
        "manage_task_board" => "管理任务板 修改任务看板 创建任务 更新任务",
        "memory_store" => "保存记忆 存储记忆 记住偏好",
        "memory_recall" => "搜索记忆 查询记忆 检索记忆 回忆",
        "memory_forget" => "删除记忆 清除记忆 忘记 遗忘",
        "pdf_read" => "读取pdf 解析pdf 阅读文档",
        "screenshot" => "截图 截屏 屏幕捕获",
        "image_asset_read" => "查看图片 读取图片 图片资产 图像资源",
        "Config" => "系统设置 配置管理 修改配置",
        "McpStatus" => "mcp状态 服务状态 连接状态",
        "Sleep" => "休眠 延时 等待一段时间",
        "batch" => "批量调用 批处理 并行执行",
        _ => "",
    }
}

fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut previous_cjk = None;
    for character in text.chars().flat_map(char::to_lowercase) {
        if is_cjk(character) {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
            tokens.push(character.to_string());
            if let Some(previous) = previous_cjk {
                tokens.push(format!("{previous}{character}"));
            }
            previous_cjk = Some(character);
        } else {
            previous_cjk = None;
            if character.is_alphanumeric() {
                word.push(character);
            } else if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
        }
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    tokens
}

fn is_cjk(character: char) -> bool {
    matches!(character, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{323af}')
}

#[cfg(test)]
#[path = "discovery_tests.rs"]
mod tests;
