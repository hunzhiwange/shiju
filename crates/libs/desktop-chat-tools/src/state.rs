mod context_positions;
use desktop_settings_skills::types::SkillsDirectoryScope;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SessionToolBucket {
    ReadOnly,
    Edit,
    Execution,
    Browser,
    Agent,
    Other,
}

impl SessionToolBucket {
    pub const ALL: [Self; 6] =
        [Self::ReadOnly, Self::Edit, Self::Execution, Self::Browser, Self::Agent, Self::Other];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SessionToolGroup {
    Files,
    Search,
    Execute,
    Web,
    Collaboration,
    Integration,
    Mcp,
    Other,
}

impl SessionToolGroup {
    pub const ALL: [Self; 8] = [
        Self::Files,
        Self::Search,
        Self::Execute,
        Self::Web,
        Self::Collaboration,
        Self::Integration,
        Self::Mcp,
        Self::Other,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Files => "文件",
            Self::Search => "搜索",
            Self::Execute => "执行",
            Self::Web => "联网",
            Self::Collaboration => "协作",
            Self::Integration => "系统",
            Self::Mcp => "MCP",
            Self::Other => "其他",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Files => "读取、写入和修改工作区文件。",
            Self::Search => "查找文件、文本和代码位置。",
            Self::Execute => "运行命令、补丁和版本控制操作。",
            Self::Web => "浏览页面、联网请求和搜索。",
            Self::Collaboration => "委托代理、提问、计划和任务协作。",
            Self::Integration => "系统配置、状态和集成能力。",
            Self::Mcp => "",
            Self::Other => "当前未归类的工具。",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionToolSelectorTab {
    Agent,
    Tools,
    Skills,
}

impl SessionToolSelectorTab {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Agent => "智能体",
            Self::Tools => "工具",
            Self::Skills => "技能",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvancedToolSurfaceState {
    Available,
    Planned,
}

impl AdvancedToolSurfaceState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Planned => "planned",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AdvancedToolSurfaceSpec {
    pub label: &'static str,
    pub state: AdvancedToolSurfaceState,
}

pub fn explicit_advanced_tool_surface_spec(
    tool_id: &str,
) -> Option<AdvancedToolSurfaceSpec> {
    tool_id.starts_with("mcp_").then_some(AdvancedToolSurfaceSpec {
        label: "mcp_* 集成",
        state: AdvancedToolSurfaceState::Planned,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeEntry {
    pub document_count: u64,
    pub chunk_count: u64,
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeRequest {
    tenant: String,
    session: String,
    version: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum KnowledgeRefresh {
    Stale,
    Failed,
    /// IDs removed by an authoritative full listing.
    Updated(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct KnowledgeSnapshot {
    pub scope: String,
    pub session: String,
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct KnowledgeSelection {
    pub refresh_on_return: bool,
    validated: bool,
    pub refresh_failed: bool,
    tenant: String,
    session: String,
    pending: Option<KnowledgeRequest>,
    selected: Vec<String>,
    draft: Option<(KnowledgeSnapshot, String)>,
    recent: Vec<String>,
    entries: Vec<KnowledgeEntry>,
    pub query: String,
}

impl KnowledgeSelection {
    pub fn restore(&mut self, tenant: &str, session: &str, mut ids: Vec<String>) {
        let mut seen = BTreeSet::new();
        ids.retain(|id| !id.trim().is_empty() && seen.insert(id.clone()));
        *self = Self {
            tenant: tenant.into(),
            session: session.into(),
            recent: ids.clone(),
            selected: ids,
            ..Self::default()
        };
    }

    pub fn refreshing(&self) -> bool {
        self.pending.is_some()
    }

    pub fn matches_scope(&self, tenant: &str, session: &str) -> bool {
        self.tenant == tenant && self.session == session
    }

    pub fn validated_snapshot(&self) -> Option<KnowledgeSnapshot> {
        (self.validated && !self.selected.is_empty()).then(|| KnowledgeSnapshot {
            scope: self.tenant.clone(),
            session: self.session.clone(),
            ids: self.snapshot(),
        })
    }

    pub fn can_confirm(&self) -> bool {
        self.validated && !self.refreshing() && !self.refresh_failed && !self.selected.is_empty()
    }

    pub fn confirm_draft(&mut self, snapshot: KnowledgeSnapshot, prompt: String) -> Option<String> {
        self.clear();
        self.draft.replace((snapshot, prompt)).map(|(_, previous)| previous)
    }

    pub fn take_draft(&mut self) -> Option<KnowledgeSnapshot> {
        self.draft.take().map(|(snapshot, _)| snapshot)
    }

    pub fn snapshot(&self) -> Vec<String> {
        self.selected.clone()
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selected.iter().any(|item| item == id)
    }

    pub fn toggle(&mut self, id: &str) {
        if self.is_selected(id) {
            self.selected.retain(|item| item != id);
        } else if self.entries.iter().any(|entry| entry.id == id) {
            self.selected.insert(0, id.into());
            self.recent.retain(|item| item != id);
            self.recent.insert(0, id.into());
        }
    }

    pub fn clear(&mut self) {
        self.selected.clear();
    }

    pub fn label<'a>(&'a self, id: &'a str) -> &'a str {
        self.entries.iter().find(|item| item.id == id)
            .map(|item| item.name.as_str()).unwrap_or(id)
    }

    pub fn recent(&self, id: &str) -> bool {
        self.recent.iter().any(|item| item == id)
    }

    // Rank only the current tenant's loaded labels. Draft text stays local.
    pub fn suggested(&self, draft: &str) -> Option<&str> {
        if !self.validated
            || self.refreshing()
            || self.refresh_failed
            || !self.query.trim().is_empty()
            || draft.trim().is_empty()
        {
            return None;
        }
        let question = draft.chars().take(512).collect::<String>().to_lowercase();
        let pairs: BTreeSet<_> = question
            .chars()
            .zip(question.chars().skip(1))
            .filter(|(a, b)| matches!(*a, '一'..='鿿') && matches!(*b, '一'..='鿿'))
            .collect();
        let words: BTreeSet<_> = question
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() > 2 && w.is_ascii())
            .filter(|w| !matches!(*w, "how" | "can" | "the" | "please" | "and" | "for" | "what"))
            .collect();
        self.entries
            .iter()
            .filter(|entry| entry.chunk_count > 0 && !self.is_selected(&entry.id))
            .filter_map(|entry| {
                let name = entry.name.trim().to_lowercase();
                let text = format!("{name} {}", entry.description.to_lowercase());
                let exact = name.chars().count() >= 2 && question.contains(&name);
                let overlap = text
                    .chars()
                    .zip(text.chars().skip(1))
                    .filter(|pair| pairs.contains(pair))
                    .collect::<BTreeSet<_>>()
                    .len();
                let matches = text
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|word| words.contains(*word))
                    .collect::<BTreeSet<_>>()
                    .len();
                let score = usize::from(exact) * 1000 + overlap + matches;
                (score > 0).then_some((score, entry.id.as_str()))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, id)| id)
    }

    pub fn visible(&self) -> Vec<&KnowledgeEntry> {
        let query = self.query.trim().to_lowercase();
        let mut entries: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| {
                query.is_empty()
                    || entry.name.to_lowercase().contains(&query)
                    || entry.description.to_lowercase().contains(&query)
            })
            .collect();
        let ranks: BTreeMap<_, _> = self
            .recent
            .iter()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        entries.sort_by_key(|entry| ranks.get(&entry.id).copied().unwrap_or(usize::MAX));
        entries
    }

    pub fn begin_refresh(&mut self) -> KnowledgeRequest {
        use std::sync::atomic::{AtomicU64, Ordering};
        // A newly constructed selector may reopen the same session.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let request = KnowledgeRequest {
            tenant: self.tenant.clone(),
            session: self.session.clone(),
            version: NEXT.fetch_add(1, Ordering::Relaxed),
        };
        self.refresh_failed = false;
        self.pending = Some(request.clone());
        request
    }

    /// Supply the complete, unfiltered listing, or None on loading failure.
    pub fn finish_refresh(
        &mut self,
        request: &KnowledgeRequest,
        entries: Option<Vec<KnowledgeEntry>>,
    ) -> KnowledgeRefresh {
        if self.pending.as_ref() != Some(request) {
            return KnowledgeRefresh::Stale;
        }
        self.pending = None;
        let Some(mut entries) = entries else {
            self.refresh_failed = true;
            return KnowledgeRefresh::Failed;
        };
        let mut valid = BTreeSet::new();
        entries.retain(|entry| !entry.id.trim().is_empty() && valid.insert(entry.id.clone()));
        let mut removed = Vec::new();
        self.selected.retain(|id| {
            if valid.contains(id) {
                return true;
            }
            removed.push(id.clone());
            false
        });
        self.recent.retain(|id| valid.contains(id));
        self.validated = true;
        self.entries = entries;
        KnowledgeRefresh::Updated(removed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManualContextItem {
    Tool(String),
    Skill(String),
    Shiju(u64),
}

#[derive(Debug, Clone)]
pub struct SessionToolSelectorState {
    pub knowledge: KnowledgeSelection,
    enabled_buckets: BTreeSet<SessionToolBucket>,
    explicit_allowed_tools: Option<BTreeSet<String>>,
    positions: context_positions::ContextPositions,
    manual_tools: BTreeSet<String>,
    manual_skills: BTreeSet<String>,
    selected_shiju_skills: BTreeMap<u64, ShijuSkillSelection>,
    collapsed_groups: BTreeSet<SessionToolGroup>,
    active_tab: SessionToolSelectorTab,
    query: String,
    skill_directory_scope: SkillsDirectoryScope,
}

impl Default for SessionToolSelectorState {
    fn default() -> Self {
        Self {
            knowledge: KnowledgeSelection::default(),
            enabled_buckets: SessionToolBucket::ALL.into_iter().collect(),
            explicit_allowed_tools: None,
            positions: Default::default(),
            manual_tools: BTreeSet::new(),
            manual_skills: BTreeSet::new(),
            selected_shiju_skills: BTreeMap::new(),
            collapsed_groups: BTreeSet::new(),
            active_tab: SessionToolSelectorTab::Agent,
            query: String::new(),
            skill_directory_scope: SkillsDirectoryScope::All,
        }
    }
}

impl SessionToolSelectorState {
    pub fn active_tab(&self) -> SessionToolSelectorTab {
        self.active_tab
    }

    pub fn select_tab(&mut self, tab: SessionToolSelectorTab) {
        self.active_tab = tab;
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn set_query(&mut self, query: String) {
        self.query = query;
    }

    pub fn skill_directory_scope(&self) -> SkillsDirectoryScope {
        self.skill_directory_scope
    }

    pub fn select_skill_directory_scope(&mut self, scope: SkillsDirectoryScope) {
        self.skill_directory_scope = scope;
    }

    pub fn is_bucket_enabled(&self, bucket: SessionToolBucket) -> bool {
        self.enabled_buckets.contains(&bucket)
    }

    pub fn reset(&mut self) {
        self.knowledge = KnowledgeSelection::default();
        self.enabled_buckets = SessionToolBucket::ALL.into_iter().collect();
        self.explicit_allowed_tools = None;
        self.clear_manual_context_selection();
        self.query.clear();
    }

    pub fn toggle_bucket(&mut self, bucket: SessionToolBucket) -> bool {
        if self.enabled_buckets.contains(&bucket) {
            if self.enabled_buckets.len() == 1 {
                return false;
            }
            self.enabled_buckets.remove(&bucket);
            return true;
        }
        self.enabled_buckets.insert(bucket);
        true
    }

    #[cfg(test)]
    pub fn has_custom_tool_selection(&self) -> bool {
        self.explicit_allowed_tools.is_some()
    }

    pub fn has_tool_filter(&self) -> bool {
        self.explicit_allowed_tools.is_some()
            || self.enabled_buckets.len() != SessionToolBucket::ALL.len()
    }

    pub fn has_manual_context_selection(&self) -> bool {
        !self.manual_tools.is_empty()
            || !self.manual_skills.is_empty()
            || !self.selected_shiju_skills.is_empty()
    }

    pub fn clear_manual_context_selection(&mut self) {
        self.positions = Default::default();
        self.manual_tools.clear();
        self.manual_skills.clear();
        self.selected_shiju_skills.clear();
    }

    pub fn remove_manual_context_item(&mut self, item: ManualContextItem) {
        self.positions.remove(&item);
        match item {
            ManualContextItem::Tool(id) => {
                self.manual_tools.remove(&id);
            }
            ManualContextItem::Skill(id) => {
                self.manual_skills.remove(&id);
            }
            ManualContextItem::Shiju(id) => {
                self.selected_shiju_skills.remove(&id);
            }
        }
    }

    pub fn toggle_manual_tool(&mut self, tool_id: &str) {
        let tool_id = tool_id.trim();
        if tool_id.is_empty() {
            return;
        }
        if !self.manual_tools.insert(tool_id.to_string()) {
            self.remove_manual_context_item(ManualContextItem::Tool(tool_id.to_owned()));
        }
    }

    pub fn is_manual_tool_selected(&self, tool_id: &str) -> bool {
        self.manual_tools.contains(tool_id)
    }

    pub fn selected_manual_tools(&self) -> Vec<String> {
        self.manual_tools.iter().cloned().collect()
    }

    pub fn toggle_manual_skill(&mut self, skill_id: &str) {
        let skill_id = skill_id.trim();
        if skill_id.is_empty() {
            return;
        }
        if !self.manual_skills.insert(skill_id.to_string()) {
            self.remove_manual_context_item(ManualContextItem::Skill(skill_id.to_owned()));
        }
    }

    pub fn select_manual_skill(&mut self, skill_id: &str) {
        let skill_id = skill_id.trim();
        if !skill_id.is_empty() {
            self.manual_skills.insert(skill_id.to_string());
        }
    }

    pub fn is_manual_skill_selected(&self, skill_id: &str) -> bool {
        self.manual_skills.contains(skill_id)
    }

    pub fn selected_manual_skills(&self) -> Vec<String> {
        self.manual_skills.iter().cloned().collect()
    }

    pub fn toggle_shiju_skill(&mut self, selection: ShijuSkillSelection) {
        let skill_id = selection.skill_id();
        if self.is_shiju_skill_selected(skill_id) {
            self.remove_manual_context_item(ManualContextItem::Shiju(skill_id));
        } else {
            self.selected_shiju_skills.insert(skill_id, selection);
        }
    }

    pub fn is_shiju_skill_selected(&self, skill_id: u64) -> bool {
        self.selected_shiju_skills.contains_key(&skill_id)
    }

    pub fn selected_shiju_skills(&self) -> Vec<ShijuSkillSelection> {
        self.selected_shiju_skills.values().cloned().collect()
    }

    pub fn select_all_tools(&mut self, tools: &[String]) {
        let bucket_filtered_tools = self.bucket_filtered_tools(tools);
        if bucket_filtered_tools.is_empty() {
            self.explicit_allowed_tools = None;
            return;
        }

        self.explicit_allowed_tools = None;
        self.normalize_explicit_tools(&bucket_filtered_tools);
    }

    pub fn invert_tools(&mut self, tools: &[String]) -> bool {
        let bucket_filtered_tools = self.bucket_filtered_tools(tools);
        if bucket_filtered_tools.len() <= 1 {
            return false;
        }

        let enabled_tools = self.filter_tools(tools);
        let inverted_tools = bucket_filtered_tools
            .iter()
            .filter(|tool_id| !enabled_tools.iter().any(|candidate| candidate == *tool_id))
            .cloned()
            .collect::<BTreeSet<_>>();

        if inverted_tools.is_empty() {
            return false;
        }

        self.explicit_allowed_tools = Some(inverted_tools);
        self.normalize_explicit_tools(&bucket_filtered_tools);
        true
    }

    pub fn reconcile_tools(&mut self, tools: &[String]) {
        let bucket_filtered_tools = self.bucket_filtered_tools(tools);
        self.normalize_explicit_tools(&bucket_filtered_tools);
    }

    pub fn is_group_collapsed(&self, group: SessionToolGroup) -> bool {
        self.collapsed_groups.contains(&group)
    }

    pub fn toggle_group_collapsed(&mut self, group: SessionToolGroup) {
        if !self.collapsed_groups.insert(group) {
            self.collapsed_groups.remove(&group);
        }
    }

    fn bucket_filtered_tools(&self, tools: &[String]) -> Vec<String> {
        tools
            .iter()
            .filter(|tool_id| self.is_bucket_enabled(tool_bucket(tool_id)))
            .cloned()
            .collect()
    }

    fn normalize_explicit_tools(&mut self, bucket_filtered_tools: &[String]) {
        let Some(selected_tools) = self.explicit_allowed_tools.as_mut() else {
            return;
        };

        selected_tools
            .retain(|tool_id| bucket_filtered_tools.iter().any(|candidate| candidate == tool_id));

        if selected_tools.is_empty() || selected_tools.len() == bucket_filtered_tools.len() {
            self.explicit_allowed_tools = None;
        }
    }

    pub fn available_tools_for_group(
        &self,
        tools: &[String],
        group: SessionToolGroup,
    ) -> Vec<String> {
        self.bucket_filtered_tools(tools)
            .into_iter()
            .filter(|tool_id| tool_group(tool_id) == group)
            .collect()
    }

    pub fn toggle_tool(&mut self, tools: &[String], tool_id: &str) -> bool {
        let bucket_filtered_tools = self.bucket_filtered_tools(tools);
        if !bucket_filtered_tools.iter().any(|candidate| candidate == tool_id) {
            return true;
        }

        let enabled_tools = self.filter_tools(tools);
        let selected_tools = self
            .explicit_allowed_tools
            .get_or_insert_with(|| bucket_filtered_tools.iter().cloned().collect());

        if selected_tools.contains(tool_id) {
            if enabled_tools.len() == 1 {
                return false;
            }
            selected_tools.remove(tool_id);
        } else {
            selected_tools.insert(tool_id.to_string());
        }

        self.normalize_explicit_tools(&bucket_filtered_tools);
        true
    }

    pub fn toggle_group_tools(&mut self, tools: &[String], group: SessionToolGroup) -> bool {
        let group_tools = self.available_tools_for_group(tools, group);
        if group_tools.is_empty() {
            return true;
        }

        let bucket_filtered_tools = self.bucket_filtered_tools(tools);
        let enabled_tools = self.filter_tools(tools);
        let enabled_in_group = group_tools
            .iter()
            .filter(|tool_id| enabled_tools.iter().any(|candidate| candidate == *tool_id))
            .count();

        let selected_tools = self
            .explicit_allowed_tools
            .get_or_insert_with(|| bucket_filtered_tools.iter().cloned().collect());

        if enabled_in_group == group_tools.len() {
            if enabled_tools.len() == enabled_in_group {
                return false;
            }
            for tool_id in &group_tools {
                selected_tools.remove(tool_id);
            }
        } else {
            for tool_id in &group_tools {
                selected_tools.insert(tool_id.clone());
            }
        }

        self.normalize_explicit_tools(&bucket_filtered_tools);
        true
    }

    pub fn filter_tools(&self, tools: &[String]) -> Vec<String> {
        let bucket_filtered_tools = self.bucket_filtered_tools(tools);
        let Some(selected_tools) = self.explicit_allowed_tools.as_ref() else {
            return bucket_filtered_tools;
        };

        let filtered = bucket_filtered_tools
            .iter()
            .filter(|tool_id| selected_tools.contains(tool_id.as_str()))
            .cloned()
            .collect::<Vec<_>>();

        if filtered.is_empty() && !bucket_filtered_tools.is_empty() {
            bucket_filtered_tools
        } else {
            filtered
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShijuSkillSelection {
    skill_id: u64,
    slug: String,
    display_name: String,
}

impl ShijuSkillSelection {
    pub fn new(skill_id: u64, slug: String, display_name: String) -> Self {
        Self { skill_id, slug, display_name }
    }

    pub fn skill_id(&self) -> u64 {
        self.skill_id
    }

    pub fn slug(&self) -> &str {
        &self.slug
    }

    pub fn display_name(&self) -> &str {
        &self.display_name
    }
}

pub fn tool_bucket(tool_id: &str) -> SessionToolBucket {
    match tool_id {
        "read" | "file_read" | "read_file" | "pdf_read" | "grep" | "content_search"
        | "glob" | "glob_search" | "code_search" | "codesearch" | "lsp" => {
            SessionToolBucket::ReadOnly
        }
        "write" | "file_write" | "apply_patch" | "edit" | "edit_file" | "editfile"
        | "file_edit" | "notebook_edit" => SessionToolBucket::Edit,
        "bash" | "shell" | "bash_wait" | "bash_cancel" | "process" => {
            SessionToolBucket::Execution
        }
        "browser" | "browser_open" | "http_request" | "web_fetch" | "fetch_webpage"
        | "web_search" | "websearch" | "web_search_tool" | "screenshot" => {
            SessionToolBucket::Browser
        }
        "AgentTool"
        | "create_thread"
        | "fork_thread"
        | "list_threads"
        | "read_thread"
        | "send_message_to_thread"
        | "set_thread_title"
        | "set_thread_pinned"
        | "set_thread_archived"
        | "wait_threads"
        | "Agent"
        | "agent"
        | "schedule"
        | "cron_add"
        | "cron_list"
        | "cron_preview"
        | "cron_remove"
        | "cron_update"
        | "cron_run"
        | "cron_runs"
        | "todoread"
        | "todowrite"
        | "question"
        | "skill" => SessionToolBucket::Agent,
        _ => SessionToolBucket::Other,
    }
}

pub fn tool_group(tool_id: &str) -> SessionToolGroup {
    match tool_id {
        "read" | "file_read" | "pdf_read" | "write" | "file_write" => {
            SessionToolGroup::Files
        }
        "grep" | "content_search" | "glob" | "glob_search" | "code_search" | "codesearch"
        | "lsp" => SessionToolGroup::Search,
        "apply_patch" | "edit" | "edit_file" | "editfile" | "file_edit" | "notebook_edit"
        | "bash" | "shell" | "bash_wait" | "bash_cancel" | "process" => {
            SessionToolGroup::Execute
        }
        "browser" | "browser_open" | "http_request" | "web_fetch" | "fetch_webpage"
        | "web_search" | "websearch" | "web_search_tool" | "screenshot" => SessionToolGroup::Web,
        "AgentTool"
        | "create_thread"
        | "fork_thread"
        | "list_threads"
        | "read_thread"
        | "send_message_to_thread"
        | "set_thread_title"
        | "set_thread_pinned"
        | "set_thread_archived"
        | "wait_threads"
        | "Agent"
        | "agent"
        | "question"
        | "skill"
        | "schedule"
        | "cron_add"
        | "cron_list"
        | "cron_preview"
        | "cron_remove"
        | "cron_update"
        | "cron_run"
        | "cron_runs"
        | "todoread"
        | "todowrite" => SessionToolGroup::Collaboration,
        "batch" => SessionToolGroup::Integration,
        id if id.starts_with("mcp__") => SessionToolGroup::Mcp,
        _ => SessionToolGroup::Other,
    }
}

pub fn tool_display_name(tool_id: &str) -> String {
    match tool_id {
        "read" | "file_read" => "读取文件".to_string(),
        "pdf_read" => "读取文档".to_string(),
        "ls" => "目录列表".to_string(),
        "write" | "file_write" => "写入文件".to_string(),
        "apply_patch" => "补丁编辑".to_string(),
        "grep" => "文本搜索".to_string(),
        "content_search" => "内容搜索".to_string(),
        "glob" => "文件匹配".to_string(),
        "glob_search" => "组合搜索".to_string(),
        "code_search" | "codesearch" => "代码检索".to_string(),
        "bash" | "shell" => "命令行".to_string(),
        "bash_wait" => "等待命令".to_string(),
        "bash_cancel" => "停止命令".to_string(),
        "process" => "后台进程".to_string(),
        "git_operations" => "Git 操作".to_string(),
        "browser" => "浏览器交互".to_string(),
        "browser_open" => "打开页面".to_string(),
        "computer_control" => "电脑操控".to_string(),
        "memo_create" => "新建备忘录".to_string(),
        "sticky_create" => "新建便签".to_string(),
        "http_request" => "网络请求".to_string(),
        "web_fetch" => "网页抓取".to_string(),
        "web_search" | "websearch" | "web_search_tool" => "联网搜索".to_string(),
        "AgentTool" | "Agent" | "agent" => "委托代理".to_string(),
        "create_thread" => "创建任务".to_string(),
        "fork_thread" => "分叉任务".to_string(),
        "list_threads" => "列出任务".to_string(),
        "read_thread" => "读取任务".to_string(),
        "send_message_to_thread" => "续发任务消息".to_string(),
        "set_thread_title" => "修改任务标题".to_string(),
        "set_thread_pinned" => "置顶任务".to_string(),
        "set_thread_archived" => "归档任务".to_string(),
        "wait_threads" => "等待任务".to_string(),
        "question" => "用户提问".to_string(),
        "cron_preview" => "预览定时任务".to_string(),
        "skill" => "加载技能".to_string(),
        _ => tool_id
            .split(['_', '-'])
            .filter(|segment| !segment.is_empty())
            .map(|segment| {
                let mut chars = segment.chars();
                match chars.next() {
                    Some(first) => {
                        let mut word = first.to_uppercase().to_string();
                        word.push_str(chars.as_str());
                        word
                    }
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

pub fn localized_tool_name(i18n: desktop_i18n::I18n, id: &str) -> String {
    let source = tool_display_name(id);
    if source == id { source } else { i18n.__(&source).to_owned() }
}
