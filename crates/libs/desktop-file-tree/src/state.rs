use iced::widget::text_editor;
#[derive(Debug, Clone)]
pub struct FindInFolderMatch {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub preview: String,
    pub match_len: usize,
}

pub const FIND_RESULTS_PAGE_SIZE: usize = 24;

pub fn find_results_page_bounds(
    result_count: usize,
    requested_page: usize,
) -> (std::ops::Range<usize>, usize, usize) {
    let page_count = result_count.div_ceil(FIND_RESULTS_PAGE_SIZE);
    let page = requested_page.min(page_count.saturating_sub(1));
    let start = page.saturating_mul(FIND_RESULTS_PAGE_SIZE).min(result_count);
    let end = start.saturating_add(FIND_RESULTS_PAGE_SIZE).min(result_count);
    (start..end, page, page_count)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReplaceState {
    #[default]
    Unavailable,
    Searching,
    Ready,
    Confirming,
    Running,
    Completed(usize),
}

#[derive(Debug, Clone)]
pub enum ReplaceAction {
    Request,
    Confirm,
    Cancel,
    Finished(Result<usize, desktop_i18n::input::Feedback>),
}

#[derive(Debug, Clone)]
pub struct FindInFolderTab {
    pub id: String,
    pub title: String,
    pub scope_path: String,
    pub query_input: String,
    pub replace_input: String,
    pub show_replace: bool,
    pub multiline: bool,
    pub query_editor: text_editor::Content,
    pub replace_editor: text_editor::Content,
    pub query: String,
    pub replace_text: String,
    pub replace_state: ReplaceState,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub use_regex: bool,
    pub running: bool,
    pub error: Option<String>,
    pub localized_error: Option<desktop_i18n::input::Feedback>,
    pub limit_reached: bool,
    pub matches: Vec<FindInFolderMatch>,
    pub results_page: usize,
}

impl FindInFolderTab {
    pub fn needs_replace_search(&self) -> bool {
        self.replace_state == ReplaceState::Unavailable
            && !self.running
            && self.error.is_none()
            && !self.query_input.trim().is_empty()
    }

    pub fn can_replace(&self) -> bool {
        !self.running
            && self.error.is_none()
            && !self.limit_reached
            && !self.matches.is_empty()
            && !self.query.is_empty()
            && self.query == self.query_input.trim()
            && matches!(
                self.replace_state,
                ReplaceState::Ready | ReplaceState::Confirming | ReplaceState::Completed(_)
            )
    }
}

pub fn toggle_file_tree_dir_expanded(ordered: &mut Vec<String>, membership: &mut std::collections::HashSet<String>, path: String) {
        if (*membership).remove(&path) {
            if let Some(pos) = (*ordered).iter().position(|item| item == &path) {
                (*ordered).remove(pos);
            }
        } else {
            (*membership).insert(path.clone());
            (*ordered).push(path);
        }
}

pub fn ensure_file_tree_dir_expanded(ordered: &mut Vec<String>, membership: &mut std::collections::HashSet<String>, path: String) {
        if (*membership).insert(path.clone()) {
            (*ordered).push(path);
        }
}
