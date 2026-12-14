use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TranscriptScrollRestore {
    pub top_message: usize,
    pub follow_tail: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptEffectIntent {
    Dumped { path: PathBuf },
    OpenExternalEditor { path: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TranscriptModeState {
    pub active: bool,
    pub lines: Vec<String>,
    pub top_line: usize,
    pub viewport_rows: usize,
    pub show_all: bool,
    pub search_bar_open: bool,
    pub search_draft: String,
    pub search_query: String,
    pub search_matches: Vec<usize>,
    pub selected_match: Option<usize>,
    pub search_restore_top: usize,
    pub restore: Option<TranscriptScrollRestore>,
}

impl TranscriptModeState {
}
