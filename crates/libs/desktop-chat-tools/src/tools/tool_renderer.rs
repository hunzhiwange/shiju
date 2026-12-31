use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

use super::apply_patch_preview::collect_apply_patch_changes;
use super::changes::parse_changes_file_summaries;
use super::diff_utils::{
    count_apply_patch_format_changes, count_unified_diff_changes, extract_diff_block,
    looks_like_unified_diff, parse_apply_patch_line_changes, parse_apply_patch_summary,
};
use super::tool_parse::{
    tool_change_file_summaries, tool_change_files, tool_error_text, tool_input,
    tool_name_from_parts, tool_output_path, tool_output_text, tool_status,
    tool_structured_diff_text, tool_summary_text,
};
use super::types::{ChangeFile, ChangeFileSummary};

const TOOL_PAYLOAD_CACHE_CAPACITY: usize = 128;

#[cfg(test)]
thread_local! {
    static TOOL_PAYLOAD_PARSE_MISSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_tool_payload_parse_misses() {
    TOOL_PAYLOAD_PARSE_MISSES.with(|counter| counter.set(0));
}

#[cfg(test)]
pub(crate) fn tool_payload_parse_misses() -> usize {
    TOOL_PAYLOAD_PARSE_MISSES.with(std::cell::Cell::get)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedToolRenderKind {
    Bash,
    Config,
    TodoCompact,
    TodoRead,
    ApplyPatch,
    Read,
    Files,
    Lsp,
    Mcp,
    GitDiff,
    Question,
    Web,
    Advanced,
    Skill,
    Workflow,
    Text,
}

pub struct ParsedApplyPatchData {
    pub files: Vec<(char, String)>,
    pub summaries_by_path: HashMap<String, ChangeFileSummary>,
    pub changes: Vec<ChangeFile>,
    pub diff: Option<String>,
    pub output_path: Option<String>,
    pub line_adds: usize,
    pub line_dels: usize,
}

pub struct ParsedToolPayload {
    pub raw: Arc<str>,
    pub raw_hash: u64,
    pub canonical_name: Arc<str>,
    pub kind: SharedToolRenderKind,
    pub value: Option<serde_json::Value>,
    pub parsed_input_json: Option<serde_json::Value>,
    pub output_text: Arc<str>,
    pub error_text: Option<Arc<str>>,
    pub summary_text: Option<Arc<str>>,
    pub read_range: Option<Arc<str>>,
    pub is_git_diff_operation: bool,
    apply_patch: OnceLock<ParsedApplyPatchData>,
}

impl ParsedToolPayload {
    pub fn raw_status(&self) -> &str {
        self.value.as_ref().map(tool_status).unwrap_or("")
    }

    pub fn raw_input(&self) -> &str {
        self.value.as_ref().map(tool_input).unwrap_or("")
    }

    pub fn apply_patch_data(&self) -> Option<&ParsedApplyPatchData> {
        let value = self.value.as_ref()?;
        Some(self.apply_patch.get_or_init(|| build_apply_patch_data(value, &self.output_text)))
    }
}

fn build_apply_patch_data(value: &serde_json::Value, output: &str) -> ParsedApplyPatchData {
    let input = tool_input(value);
    let structured_summaries = tool_change_file_summaries(value);
    let mut files = if structured_summaries.is_empty() {
        parse_apply_patch_summary(output)
    } else {
        structured_summaries.iter().map(|c| (c.kind, c.path.clone())).collect()
    };
    let diff = tool_structured_diff_text(value).or_else(|| extract_diff_block(output));
    let change_summaries = if structured_summaries.is_empty() {
        parse_changes_file_summaries(output)
    } else {
        structured_summaries
    };
    let summaries_by_path = change_summaries
        .iter()
        .map(|c| (c.path.clone(), c.clone()))
        .collect::<HashMap<String, ChangeFileSummary>>();
    if !summaries_by_path.is_empty() {
        files.retain(|(_, path)| summaries_by_path.contains_key(path));
        if files.is_empty() {
            files = change_summaries.iter().map(|c| (c.kind, c.path.clone())).collect();
        }
    }
    let changes = if !summaries_by_path.is_empty() {
        let structured_changes = tool_change_files(value);
        if structured_changes.is_empty() {
            collect_apply_patch_changes(output, input)
        } else {
            structured_changes
        }
    } else {
        Vec::new()
    };
    let output_path = tool_output_path(value);
    let (mut line_adds, mut line_dels) = parse_apply_patch_line_changes(output);
    if line_adds == 0 && line_dels == 0 {
        if let Some(d) = diff.as_deref() {
            (line_adds, line_dels) = count_unified_diff_changes(d);
        } else if looks_like_unified_diff(input) {
            (line_adds, line_dels) = count_unified_diff_changes(input);
        } else if input.contains("*** Begin Patch") {
            (line_adds, line_dels) = count_apply_patch_format_changes(input);
        }
    }

    ParsedApplyPatchData {
        files,
        summaries_by_path,
        changes,
        diff,
        output_path,
        line_adds,
        line_dels,
    }
}

#[derive(Default)]
struct ToolPayloadCache {
    entries: HashMap<(u64, usize), Arc<ParsedToolPayload>>,
    order: VecDeque<(u64, usize)>,
}

impl ToolPayloadCache {
    fn get(&mut self, key: (u64, usize), raw: &str) -> Option<Arc<ParsedToolPayload>> {
        let entry = self.entries.get(&key)?;
        if entry.raw.as_ref() != raw {
            return None;
        }
        let cloned = Arc::clone(entry);
        if self.order.back() != Some(&key) {
            if let Some(pos) = self.order.iter().position(|item| *item == key) {
                self.order.remove(pos);
            }
            self.order.push_back(key);
        }
        Some(cloned)
    }

    fn insert(&mut self, key: (u64, usize), value: Arc<ParsedToolPayload>) {
        if self.entries.contains_key(&key) {
            if let Some(pos) = self.order.iter().position(|item| *item == key) {
                self.order.remove(pos);
            }
        } else if self.entries.len() >= TOOL_PAYLOAD_CACHE_CAPACITY
            && let Some(evicted) = self.order.pop_front()
        {
            self.entries.remove(&evicted);
        }
        self.entries.insert(key, value);
        self.order.push_back(key);
    }
}

fn tool_payload_cache() -> &'static Mutex<ToolPayloadCache> {
    static CACHE: OnceLock<Mutex<ToolPayloadCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(ToolPayloadCache::default()))
}

fn hash_tool_raw(raw: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    raw.hash(&mut hasher);
    hasher.finish()
}

fn classify_render_kind(
    tool_name: &str,
    value: Option<&serde_json::Value>,
) -> SharedToolRenderKind {
    if super::mcp_view::is_mcp_tool_name(tool_name)
        || value.is_some_and(super::mcp_view::has_mcp_payload)
    {
        return SharedToolRenderKind::Mcp;
    }

    match tool_name {
        "bash" | "shell" => SharedToolRenderKind::Bash,
        "Config" | "config" => SharedToolRenderKind::Config,
        "todowrite" => SharedToolRenderKind::TodoCompact,
        "todoread" => SharedToolRenderKind::TodoRead,
        "apply_patch" => SharedToolRenderKind::ApplyPatch,
        "read" | "file_read" | "pdf_read" | "read_file" => SharedToolRenderKind::Read,
        "write" | "file_write" | "file_edit" | "notebook_edit" | "glob" | "glob_search"
        | "grep" | "content_search" | "codesearch" => SharedToolRenderKind::Files,
        "lsp" => SharedToolRenderKind::Lsp,
        "git_diff" | "git_operations" => SharedToolRenderKind::GitDiff,
        "question" | "AskUserQuestion" => SharedToolRenderKind::Question,
        "web_fetch" | "fetch_webpage" | "http_request" | "web_search" => SharedToolRenderKind::Web,
        "skill" => SharedToolRenderKind::Skill,
        "workflow_node" => SharedToolRenderKind::Workflow,
        "AgentTool" | "Agent" | "browser" | "browser_open" | "open_browser_page"
        | "task_complete" => SharedToolRenderKind::Advanced,
        _ => SharedToolRenderKind::Text,
    }
}

fn parse_read_range_from_value(
    tool_name: &str,
    parsed_input: Option<&serde_json::Value>,
) -> Option<Arc<str>> {
    if !matches!(tool_name, "read" | "file_read") {
        return None;
    }
    let value = parsed_input?;
    let mut parts = Vec::new();
    if let Some(offset) = value.get("offset").and_then(|item| item.as_u64()) {
        parts.push(format!("offset={}", offset.max(1)));
    }
    if let Some(limit) = value.get("limit").and_then(|item| item.as_u64()) {
        parts.push(format!("limit={limit}"));
    }
    if parts.is_empty() { None } else { Some(Arc::from(parts.join(", "))) }
}

pub fn parsed_tool_payload(raw: &str) -> Option<Arc<ParsedToolPayload>> {
    let raw_hash = hash_tool_raw(raw);
    let key = (raw_hash, raw.len());
    if let Ok(mut cache) = tool_payload_cache().lock()
        && let Some(hit) = cache.get(key, raw)
    {
        return Some(hit);
    }

    let (first, rest) = raw.split_once('\n')?;
    #[cfg(test)]
    TOOL_PAYLOAD_PARSE_MISSES.with(|counter| counter.set(counter.get().saturating_add(1)));

    let value = serde_json::from_str::<serde_json::Value>(rest.trim()).ok();
    let tool_name = tool_name_from_parts(first, value.as_ref())?;
    let kind = classify_render_kind(&tool_name, value.as_ref());
    let input = value.as_ref().map(tool_input).unwrap_or("");
    let parsed_input_json = if input.trim_start().starts_with('{') {
        serde_json::from_str::<serde_json::Value>(input.trim()).ok()
    } else {
        None
    };
    let output_text: Arc<str> =
        Arc::from(value.as_ref().and_then(tool_output_text).unwrap_or_default());
    let error_text = value.as_ref().and_then(tool_error_text).map(Arc::<str>::from);
    let summary_text = value.as_ref().and_then(tool_summary_text).map(Arc::<str>::from);
    let read_range = parse_read_range_from_value(&tool_name, parsed_input_json.as_ref());
    let is_git_diff_operation = tool_name == "git_diff"
        || (tool_name == "git_operations"
            && parsed_input_json
                .as_ref()
                .and_then(|args| args.get("operation"))
                .and_then(serde_json::Value::as_str)
                == Some("diff"));

    let entry = Arc::new(ParsedToolPayload {
        raw: Arc::from(raw),
        raw_hash,
        canonical_name: Arc::from(tool_name),
        kind,
        value,
        parsed_input_json,
        output_text,
        error_text,
        summary_text,
        read_range,
        is_git_diff_operation,
        apply_patch: OnceLock::new(),
    });
    if let Ok(mut cache) = tool_payload_cache().lock() {
        cache.insert(key, Arc::clone(&entry));
    }
    Some(entry)
}

pub fn shared_tool_render_kind(raw: &str) -> Option<SharedToolRenderKind> {
    parsed_tool_payload(raw).map(|parsed| parsed.kind)
}

pub fn render_shared_tool_view<T>(
    raw: &str,
    mut render: impl FnMut(SharedToolRenderKind) -> Option<T>,
) -> Option<T> {
    let kind = shared_tool_render_kind(raw)?;
    render(kind)
        .or_else(|| {
            (kind == SharedToolRenderKind::TodoCompact)
                .then(|| render(SharedToolRenderKind::TodoRead))
                .flatten()
        })
        .or_else(|| {
            (kind != SharedToolRenderKind::Text)
                .then(|| render(SharedToolRenderKind::Text))
                .flatten()
        })
}

pub struct ViewInput<'a> {
    pub card: crate::card_input::CardInput<'a>,
    pub result: super::result_input::ResultInput<'a>,
    pub file_filter: &'a str,
    pub file_hovered: Option<&'a str>,
}
#[allow(clippy::too_many_arguments)]
pub fn view<'a, M: Clone + 'static>(
    input: &ViewInput<'a>,
    m: usize,
    t: usize,
    raw: &str,
    diff: &impl Fn(String, Option<String>, String, String) -> iced::Element<'a, M>,
    todos: impl Fn() -> Option<(Vec<todo_types::Todo>, Option<String>)>,
    card: fn(crate::card_input::Message<M>) -> M,
    plain: fn(crate::card_input::Message) -> M,
    advanced: fn(crate::advanced_input::Message) -> M,
) -> Option<iced::Element<'a, M>> {
    render_shared_tool_view(raw, |kind| match kind {
        SharedToolRenderKind::Bash => {
            super::bash_view::tool_bash_view(&input.card, m, t, raw).map(|v| v.map(plain))
        }
        SharedToolRenderKind::Config => {
            super::config_view::tool_config_view(&input.card, m, t, raw).map(|v| v.map(plain))
        }
        SharedToolRenderKind::Read => {
            super::read_view::tool_read_view(&input.card, m, t, raw).map(|v| v.map(plain))
        }
        SharedToolRenderKind::Skill => {
            super::skill_view::tool_skill_view(&input.card, m, t, raw).map(|v| v.map(plain))
        }
        SharedToolRenderKind::Text => {
            super::text_view::tool_text_view(&input.card, m, t, raw).map(|v| v.map(plain))
        }
        SharedToolRenderKind::Web => {
            super::web_view::tool_web_view(&input.card, m, t, raw).map(|v| v.map(plain))
        }
        SharedToolRenderKind::Workflow => {
            super::workflow_view::tool_workflow_view(&input.card, m, t, raw).map(|v| v.map(plain))
        }
        SharedToolRenderKind::Lsp => {
            super::lsp_view::tool_lsp_view(&input.result, m, t, raw).map(|v| v.map(plain))
        }
        SharedToolRenderKind::Mcp => {
            super::mcp_view::tool_mcp_view(&input.result, m, t, raw).map(|v| v.map(plain))
        }
        SharedToolRenderKind::Question => {
            super::question_view::tool_question_view(&input.result, m, t, raw).map(|v| v.map(plain))
        }
        SharedToolRenderKind::TodoCompact => {
            super::todo_views::tool_todowrite_compact_view(&input.card, m, t, raw)
                .map(|v| v.map(plain))
        }
        SharedToolRenderKind::TodoRead => {
            super::todo_views::tool_todos_view(&input.card, m, t, raw, &todos).map(|v| v.map(plain))
        }
        SharedToolRenderKind::ApplyPatch => {
            super::apply_patch_view::tool_apply_patch_view(&input.card, m, t, raw, diff)
                .map(|v| v.map(card))
        }
        SharedToolRenderKind::GitDiff => {
            super::git_diff_view::tool_git_diff_view(&input.result, m, t, raw, diff)
                .map(|v| v.map(card))
        }
        SharedToolRenderKind::Files => super::files_view::tool_files_view(
            &super::files_input::FilesInput {
                card: input.card.clone(),
                filter: input.file_filter,
                file_hovered: input.file_hovered,
            },
            m,
            t,
            raw,
            diff,
        )
        .map(|v| v.map(card)),
        SharedToolRenderKind::Advanced => super::advanced_view::tool_advanced_view(
            crate::advanced_input::AdvancedInput {
                i18n: input.card.i18n,
                hovered: input.card.hovered,
                text: input.card.text.clone(),
            },
            m,
            t,
            raw,
        )
        .map(|v| v.map(advanced)),
    })
}
