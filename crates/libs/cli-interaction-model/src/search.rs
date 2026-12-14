#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    QuickOpen,
    Global,
    History,
    Transcript,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub id: String,
    pub label: String,
    pub preview: String,
    pub line: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchState {
    pub mode: SearchMode,
    pub query: String,
    pub generation: u64,
    pub results: Vec<SearchResult>,
    pub selected: usize,
    pub active: bool,
    pub original_focus: String,
    pub error: Option<String>,
}

impl SearchState {
    pub fn new(mode: SearchMode, original_focus: impl Into<String>) -> Self {
        Self {
            mode,
            query: String::new(),
            generation: 0,
            results: Vec::new(),
            selected: 0,
            active: true,
            original_focus: original_focus.into(),
            error: None,
        }
    }

    pub fn cancel(&mut self) -> String {
        self.active = false;
        self.original_focus.clone()
    }
}
