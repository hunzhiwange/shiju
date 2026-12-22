use crate::{
    DiffTheme,
    git_panel::{
        diff_view::{GitDiffCommentDraft, GitDiffContextMenuState, GitDiffLineRange},
        repository_ops::RepositoryState,
        types::{ConventionalCommitType, GitWorktreeOption},
    },
};
use desktop_workspace::workspace_state::{ChatTextDiff, GitDiffFileMenuState, GitDiffSelectedLine};
use iced::widget::{Id, pane_grid, text_editor};
use std::collections::{HashMap, HashSet};
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TextDiffPreview {
    Panel,
    Chat { session: Option<String>, message: usize, tool: usize, file: String },
}

pub struct State {
    pub(crate) collapsed_text_diffs: HashSet<TextDiffPreview>,
    pub git_repository: RepositoryState,
    pub(crate) history_layout: pane_grid::State<bool>,
    pub merge_view: bool,
    pub expanded_files: Vec<String>,
    pub expanded_files_set: HashSet<String>,
    pub branches: Vec<String>,
    pub selected_branch: Option<String>,
    pub switching_branch: bool,
    pub git_worktree_options: Vec<GitWorktreeOption>,
    pub selected_git_worktree_directory: Option<String>,
    pub git_worktree_options_loading: bool,
    pub git_worktree_options_project_path: Option<String>,
    pub git_worktree_menu_open: bool,
    pub show_git_diff_summary: bool,
    pub show_git_diff_highlight: bool,
    pub diff_theme: DiffTheme,
    pub expanded_hunks: Vec<(String, usize)>,
    pub context_expansions: HashMap<(String, usize), (usize, usize)>,
    pub git_commit_message: String,
    pub git_commit_type: Option<ConventionalCommitType>,
    pub git_commit_scope: String,
    pub git_commit_description: String,
    pub git_commit_description_editor: text_editor::Content,
    pub show_git_commit_description: bool,
    pub git_commit_in_progress: bool,
    pub show_git_filter_help_modal: bool,
    pub staged_files_selected: Vec<String>,
    pub staged_hunks_selected: Vec<(String, usize)>,
    pub staged_lines_selected: Vec<(String, usize)>,
    pub staged_old_lines_selected: Vec<(String, usize)>,
    pub(crate) git_selection_repo_path: Option<String>,
    pub(crate) readonly_selection: bool,
    pub git_diff_selected_lines: Vec<GitDiffSelectedLine>,
    pub git_diff_drag_range: Option<GitDiffLineRange>,
    pub git_diff_selected_range: Option<GitDiffLineRange>,
    pub git_diff_dragging: bool,
    pub git_diff_drag_start_text: Option<String>,
    pub git_diff_last_click: Option<(String, usize, bool, web_time::Instant)>,
    pub git_diff_hovered_line: Option<(String, usize, bool)>,
    pub git_diff_comment_draft: Option<GitDiffCommentDraft>,
    pub git_diff_context_menu: Option<GitDiffContextMenuState>,
    pub git_diff_file_menu: Option<GitDiffFileMenuState>,
    pub file_menu_anchor: Option<(String, iced::Point)>,
    pub show_git_copy_modal: bool,
    pub git_copy_modal_editor: text_editor::Content,
    pub git_copy_modal_use_color: bool,
    pub git_copy_modal_code_editor: iced_code_editor::CodeEditor,
    pub show_git_custom_diff_modal: bool,
    pub git_custom_diff_hide_inputs: bool,
    pub git_custom_diff_title: String,
    pub git_custom_diff_file: Option<String>,
    pub git_custom_diff_before_editor: text_editor::Content,
    pub git_custom_diff_after_editor: text_editor::Content,
    pub chat_text_diff: Option<ChatTextDiff>,
    pub show_git_filter_options: bool,
    pub git_filter_query: String,
    pub git_filter_included: bool,
    pub git_filter_excluded: bool,
    pub git_filter_new: bool,
    pub git_filter_modified: bool,
    pub git_filter_deleted: bool,
    pub git_focused_file: Option<String>,
    pub git_hovered_file_header: Option<String>,
    pub git_panel_header_hovered: bool,
    pub git_changed_files: Vec<String>,
    pub git_changed_files_loading: bool,
    pub git_changed_files_repo_path: Option<String>,
    pub git_diff_file_metas: Vec<crate::git_panel::ops::DiffFileMeta>,
    pub git_diff_file_metas_loading: bool,
    pub git_diff_file_metas_repo_path: Option<String>,
    pub git_diff_contents: HashMap<String, (String, String)>,
    pub git_diff_contents_loading: HashSet<String>,
    pub git_diff_scroll_offset_y: f32,
    pub git_diff_scroll_viewport_h: f32,
    pub git_diff_scroll_id: Id,
    pub git_diff_fullscreen: bool,
    pub git_diff_half_fullscreen: bool,
    pub file_to_discard: Option<String>,
}
impl State {
    pub fn diff_read_only(&self) -> bool {
        self.git_repository.history
    }

    pub fn resize_history(&mut self, event: pane_grid::ResizeEvent) {
        if self.git_repository.history {
            self.history_layout.resize(event.split, event.ratio);
        }
    }

    pub fn new(show_git_diff_summary: bool, show_git_diff_highlight: bool) -> Self {
        let mut git_copy_modal_code_editor = iced_code_editor::CodeEditor::new("", "diff");
        git_copy_modal_code_editor
            .set_language(iced_code_editor::i18n::Language::ChineseSimplified);
        Self {
            git_repository: Default::default(),
            history_layout: pane_grid::State::with_configuration(pane_grid::Configuration::Split {
                axis: pane_grid::Axis::Vertical,
                ratio: 0.23,
                a: Box::new(pane_grid::Configuration::Pane(true)),
                b: Box::new(pane_grid::Configuration::Pane(false)),
            }),
            merge_view: true,
            expanded_files: vec![],
            expanded_files_set: HashSet::new(),
            collapsed_text_diffs: HashSet::new(),
            branches: vec![],
            selected_branch: None,
            switching_branch: false,
            git_worktree_options: vec![],
            selected_git_worktree_directory: None,
            git_worktree_options_loading: false,
            git_worktree_options_project_path: None,
            git_worktree_menu_open: false,
            show_git_diff_summary,
            show_git_diff_highlight,
            diff_theme: DiffTheme::GitHub,
            expanded_hunks: vec![],
            context_expansions: HashMap::new(),
            git_commit_message: String::new(),
            git_commit_type: Some(ConventionalCommitType::Feat),
            git_commit_scope: String::new(),
            git_commit_description: String::new(),
            git_commit_description_editor: iced::widget::text_editor::Content::new(),
            show_git_commit_description: false,
            git_commit_in_progress: false,
            show_git_filter_help_modal: false,
            staged_files_selected: vec![],
            staged_hunks_selected: vec![],
            staged_lines_selected: vec![],
            staged_old_lines_selected: vec![],
            git_selection_repo_path: None,
            readonly_selection: false,
            git_diff_selected_lines: vec![],
            git_diff_drag_range: None,
            git_diff_selected_range: None,
            git_diff_dragging: false,
            git_diff_drag_start_text: None,
            git_diff_last_click: None,
            git_diff_hovered_line: None,
            git_diff_comment_draft: None,
            git_diff_context_menu: None,
            git_diff_file_menu: None,
            file_menu_anchor: None,
            show_git_copy_modal: false,
            git_copy_modal_editor: iced::widget::text_editor::Content::new(),
            git_copy_modal_use_color: true,
            git_copy_modal_code_editor,
            show_git_custom_diff_modal: false,
            git_custom_diff_hide_inputs: false,
            git_custom_diff_title: String::new(),
            git_custom_diff_file: None,
            git_custom_diff_before_editor: iced::widget::text_editor::Content::new(),
            git_custom_diff_after_editor: iced::widget::text_editor::Content::new(),
            chat_text_diff: None,
            show_git_filter_options: false,
            git_filter_query: String::new(),
            git_filter_included: false,
            git_filter_excluded: false,
            git_filter_new: false,
            git_filter_modified: false,
            git_filter_deleted: false,
            git_focused_file: None,
            git_hovered_file_header: None,
            git_panel_header_hovered: false,
            git_changed_files: vec![],
            git_changed_files_loading: false,
            git_changed_files_repo_path: None,
            git_diff_file_metas: vec![],
            git_diff_file_metas_loading: false,
            git_diff_file_metas_repo_path: None,
            git_diff_contents: HashMap::new(),
            git_diff_contents_loading: HashSet::new(),
            git_diff_scroll_offset_y: 0.0,
            git_diff_scroll_viewport_h: 0.0,
            git_diff_scroll_id: iced::widget::Id::new("git_diff"),
            git_diff_fullscreen: false,
            git_diff_half_fullscreen: false,
            file_to_discard: None,
        }
    }
}
impl Default for State {
    fn default() -> Self {
        Self::new(false, false)
    }
}

impl State {
    pub(crate) fn clear_commit_selection(&mut self) {
        self.staged_files_selected.clear();
        self.staged_hunks_selected.clear();
        self.staged_lines_selected.clear();
        self.staged_old_lines_selected.clear();
        self.git_selection_repo_path = None;
    }

    pub fn apply_preferences(&mut self, cfg: &serde_json::Value) {
        for (key, setting) in [
            ("show_git_diff_summary", &mut self.show_git_diff_summary),
            ("show_git_diff_highlight", &mut self.show_git_diff_highlight),
        ] {
            if let Some(value) = cfg.get(key).and_then(serde_json::Value::as_bool) { *setting = value; }
        }
    }
}
