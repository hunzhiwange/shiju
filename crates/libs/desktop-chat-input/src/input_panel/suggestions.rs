use desktop_session::message::chat::input::{
    file_search::{
        FileSearchIndex, FileSearchResult, active_file_search_query, normalize_file_search_query,
    },
    popovers::{
        MentionCatalog, MentionRequest, MentionTarget, WorkbenchCandidate, WorkbenchTaskSchedulerPage,
    },
    slash_palette::{SlashPaletteKind, active_slash_query},
};
use iced::time::{Duration, Instant};
use iced::widget::text_editor;
use std::collections::BTreeSet;

pub(crate) const FILE_SEARCH_LIMIT: usize = 20;
const FILE_SEARCH_DEBOUNCE: Duration = Duration::from_millis(120);

#[derive(Debug)]
pub struct WorkbenchGroup {
    pub primary: WorkbenchCandidate,
    pub alternatives: Vec<WorkbenchCandidate>,
}

impl WorkbenchGroup {
    pub fn candidates(&self) -> impl Iterator<Item = &WorkbenchCandidate> {
        std::iter::once(&self.primary).chain(&self.alternatives)
    }
}

#[derive(Debug)]
pub struct MentionPicker {
    pub generation: u64,
    pub targets: Vec<MentionTarget>,
    pub page: MentionPage,
}

#[derive(Debug)]
pub enum MentionPage {
    Modes,
    Fixed { index: usize, selected: bool },
    Models { index: usize, picker: WorkbenchTaskSchedulerPage, selected: Option<String> },
}

#[derive(Debug, Default)]
pub struct State {
    pub mentions: Option<(MentionRequest, MentionCatalog)>,
    pub workbench: Option<Result<Vec<WorkbenchGroup>, ()>>,
    pub mention_picker: Option<Box<MentionPicker>>,
    pub tool_files_filter: String,
    pub(crate) file_search_index: FileSearchIndex,
    pub(crate) file_search_deadline: Option<Instant>,
    pub file_search_cache_query: String,
    pub file_search_cache_project_path: Option<String>,
    pub file_search_cache_revision: u64,
    pub file_search_cache_entries: Vec<FileSearchResult>,
    pub file_ref_hovered_index: Option<usize>,
    pub file_search_query: String,
    pub show_file_search: bool,
    pub file_search_selected_index: usize,
    pub slash_palette_query: String,
    pub show_slash_palette: bool,
    pub slash_palette_selected_index: usize,
    pub slash_palette_expanded_kinds: BTreeSet<SlashPaletteKind>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Effects {
    pub focus: bool,
    pub refresh_files: bool,
    pub scroll_slash_to_top: bool,
    pub refresh_skills: bool,
}
impl State {
    pub fn clear_files(&mut self) {
        self.mentions = None;
        self.workbench = None;
        self.mention_picker = None;
        self.show_file_search = false;
        self.file_search_query.clear();
        self.file_search_selected_index = 0;
    }
    pub fn clear_slash(&mut self) {
        self.show_slash_palette = false;
        self.slash_palette_query.clear();
        self.slash_palette_selected_index = 0;
        self.slash_palette_expanded_kinds.clear();
    }
    pub fn open_slash(&mut self, query: &str, skills_empty: bool, skills_loading: bool) -> Effects {
        let changed = self.slash_palette_query != query;
        self.show_slash_palette = true;
        self.slash_palette_query = query.to_string();
        self.slash_palette_selected_index = 0;
        self.clear_files();
        Effects {
            focus: true,
            scroll_slash_to_top: changed,
            refresh_skills: skills_empty && !skills_loading,
            ..Default::default()
        }
    }
    pub fn change_files(&mut self, value: String) -> Effects {
        self.show_file_search = !value.trim().is_empty();
        self.file_search_query = value;
        self.file_search_selected_index = 0;
        Effects { focus: true, refresh_files: self.show_file_search, ..Default::default() }
    }
    pub fn editor_action(
        &mut self,
        editor: &mut text_editor::Content,
        action: text_editor::Action,
        skills_empty: bool,
        skills_loading: bool,
    ) -> Effects {
        let edited = matches!(&action, text_editor::Action::Edit(_));
        editor.perform(action);
        if !edited {
            return Effects::default();
        }
        let line = editor.line(editor.line_count().saturating_sub(1));
        let text = line.as_ref().map_or("", |line| line.text.as_ref());
        if let Some(query) = active_slash_query(text) {
            return self.open_slash(query, skills_empty, skills_loading);
        }
        if let Some(query) = active_file_search_query(text) {
            self.clear_slash();
            if self.show_file_search && self.file_search_query == query {
                return Effects::default();
            }
            self.show_file_search = true;
            self.file_search_query = query.to_string();
            self.file_search_selected_index = 0;
            return Effects { refresh_files: true, ..Default::default() };
        }
        self.clear_files();
        self.clear_slash();
        Effects::default()
    }
    pub fn navigate_file(&mut self, down: bool, total: usize) {
        if down {
            if self.file_search_selected_index < total.min(FILE_SEARCH_LIMIT).saturating_sub(1) {
                self.file_search_selected_index += 1;
            }
        } else {
            self.file_search_selected_index = self.file_search_selected_index.saturating_sub(1);
        }
    }
    pub fn navigate_slash(&mut self, down: bool, total: usize) {
        if down {
            if self.slash_palette_selected_index < total.saturating_sub(1) {
                self.slash_palette_selected_index += 1;
            }
        } else {
            self.slash_palette_selected_index = self.slash_palette_selected_index.saturating_sub(1);
        }
    }
    pub fn clear_slash_token(&mut self, editor: &mut text_editor::Content) {
        let text = desktop_session::message::chat::input::slash_palette::clear_trailing_slash_token(
            &editor.text(),
        );
        *editor = text_editor::Content::with_text(&text);
        editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
        self.clear_slash();
    }
}

pub fn select_file(editor: &mut text_editor::Content, project_root: Option<&str>, path: &str) {
    use desktop_editor::components::input_mention_highlighter::file_mention;
    use desktop_session::message::chat::input::file_search::replace_or_append_file_mention;
    let rel_or_full_path = if let Some(project_root) = project_root {
        std::path::Path::new(path)
            .strip_prefix(project_root)
            .ok()
            .and_then(|entry| entry.to_str())
            .unwrap_or(path)
            .replace('\\', "/")
    } else {
        path.replace('\\', "/")
    };
    let replacement = file_mention(&rel_or_full_path);

    let text = replace_or_append_file_mention(&editor.text(), &replacement);
    *editor = text_editor::Content::with_text(&text);
    editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
}

impl State {
    pub fn select_file(
        &mut self,
        editor: &mut text_editor::Content,
        project_root: Option<&str>,
        path: &str,
    ) -> Effects {
        select_file(editor, project_root, path);
        self.clear_files();
        Effects { focus: true, ..Default::default() }
    }
}

pub struct CandidateInput<'a> {
    pub skills: Vec<desktop_session::message::chat::input::slash_palette::SlashPaletteCandidate>,
    pub tools: Vec<desktop_session::message::chat::input::slash_palette::SlashPaletteCandidate>,
    pub acps: Vec<desktop_session::message::chat::input::slash_palette::SlashPaletteCandidate>,
    pub providers: &'a [desktop_settings_providers::state::ProviderModelsSummary],
    pub mcp_editor: &'a str,
    pub started: bool,
    pub acp: bool,
}
pub fn candidates(
    input: CandidateInput<'_>,
) -> desktop_session::message::chat::input::slash_palette::SlashPaletteCandidates {
    use desktop_session::message::chat::input::slash_palette::{
        SlashPaletteCandidate, SlashPaletteCandidates, mcp_candidates_from_editor,
    };
    let skills = input
        .skills
        .into_iter()
        .map(|mut skill| {
            if skill.label.trim().is_empty() {
                skill.label = skill.id.clone();
            }
            skill.description =
                skill.description.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
            skill
        })
        .collect();
    let tools = if input.acp {
        Vec::new()
    } else {
        input.tools.into_iter().filter(|tool| !tool.id.trim().is_empty()).collect()
    };
    let mcps = mcp_candidates_from_editor(input.mcp_editor)
        .into_iter()
        .map(|(_, _, candidate)| candidate)
        .collect();
    if input.started {
        return SlashPaletteCandidates { skills, tools, mcps, ..Default::default() };
    }
    let mut models = Vec::new();
    for provider in input.providers {
        if !desktop_settings_providers::provider_state::provider_visible(&provider.id) {
            continue;
        }
        for model in
            provider.models.iter().filter(|model| model.enabled && model.supports_text_chat())
        {
            models.push(SlashPaletteCandidate {
                id: format!("{}/{}", provider.id, model.id),
                label: model.name.clone(),
                description: Some(provider.name.clone()),
            });
        }
    }
    SlashPaletteCandidates { skills, tools, mcps, models, acps: input.acps }
}

pub enum SelectionEffect {
    Model(String),
    Agent(Option<String>),
    Tool(String),
    Skill(String),
    Mcp(String),
}
pub fn selection_effect(
    entry: desktop_session::message::chat::input::slash_palette::SlashPaletteEntry,
) -> SelectionEffect {
    match entry.kind {
        SlashPaletteKind::Model => SelectionEffect::Model(entry.id),
        SlashPaletteKind::Acp => {
            SelectionEffect::Agent(if entry.id.trim().is_empty() { None } else { Some(entry.id) })
        }
        SlashPaletteKind::Tool => SelectionEffect::Tool(entry.id),
        SlashPaletteKind::Skill => SelectionEffect::Skill(entry.id),
        SlashPaletteKind::Mcp => SelectionEffect::Mcp(entry.id),
    }
}
pub fn mcp_toggle(editor: &str, server_name: &str) -> Option<(usize, bool)> {
    desktop_session::message::chat::input::slash_palette::mcp_candidates_from_editor(editor)
        .into_iter()
        .find(|(_, _, candidate)| candidate.id == server_name)
        .map(|(index, enabled, _)| (index, !enabled))
}

impl State {
    pub fn file_search_waiting(&self) -> bool {
        self.show_file_search
            && self.file_search_cache_query != normalize_file_search_query(&self.file_search_query)
    }

    pub fn schedule_file_search(&mut self, now: Instant) -> Option<Duration> {
        self.file_search_deadline
            .replace(now + FILE_SEARCH_DEBOUNCE)
            .is_none()
            .then_some(FILE_SEARCH_DEBOUNCE)
    }

    pub fn poll_file_search(&mut self, now: Instant) -> Option<Duration> {
        if !self.file_search_waiting() {
            self.file_search_deadline = None;
            return None;
        }
        let delay = self.file_search_deadline?.saturating_duration_since(now);
        if delay.is_zero() {
            self.file_search_deadline = None;
        }
        Some(delay)
    }

    pub fn refresh_file_cache(
        &mut self,
        file_index: &[String],
        project_path: Option<&str>,
        revision: u64,
    ) {
        let query = normalize_file_search_query(&self.file_search_query);
        let index_changed = self.file_search_cache_project_path.as_deref() != project_path
            || self.file_search_cache_revision != revision;
        if !index_changed && self.file_search_cache_query == query {
            return;
        }
        if index_changed {
            self.file_search_index = FileSearchIndex::new(file_index);
            self.file_search_cache_project_path = project_path.map(str::to_owned);
            self.file_search_cache_revision = revision;
        }
        self.file_search_cache_entries = self.file_search_index.search(&query, FILE_SEARCH_LIMIT);
        self.file_search_cache_query = query;
    }
}

impl State {
    pub fn current_file(&self) -> Option<String> {
        self.file_search_cache_entries.get(self.file_search_selected_index).map(|entry| entry.path.clone())
    }
}
