#[derive(Debug, Clone)]
pub struct GitDiffSelectedLine {
    pub file: String,
    pub line: usize,
    pub is_old: bool,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct GitDiffFileMenuState {
    pub file: String,
}

#[derive(Debug, Clone)]
pub struct ChatTextDiff {
    pub title: String,
    pub file: String,
    pub before: String,
    pub after: String,
}

#[cfg(test)]
#[path = "workspace_state_tests.rs"]
mod tests;
