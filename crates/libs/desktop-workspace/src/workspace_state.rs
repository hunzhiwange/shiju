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

#[derive(Clone)]
pub enum ChangeAction {
    Session,
    Turn(String),
    Git,
    Refresh,
    File(String),
    TreeFile(String),
    FileMenu(String),
    Directory(String),
    Filter(String),
}

/// Session navigation is independent of the working tree, even for identical paths.
pub struct ChangePanel {
    pub epoch: u64,
    pub anchor: String,
    pub session: bool,
    pub selected: Option<String>,
    pub selected_collapsed: bool,
    pub paths: Vec<String>,
    pub focused_path: Option<String>,
    pub directories: std::collections::HashSet<String>,
    pub collapsed_directories: std::collections::HashSet<String>,
    pub filter: String,
    pub revision: Option<u64>,
}

impl ChangePanel {
    pub fn new(epoch: u64, anchor: String, selected: Option<String>) -> Self {
        Self {
            epoch,
            anchor,
            session: false,
            selected,
            selected_collapsed: false,
            paths: Vec::new(),
            focused_path: None,
            directories: Default::default(),
            collapsed_directories: Default::default(),
            filter: String::new(),
            revision: None,
        }
    }

    pub fn turn(&self) -> Option<&str> {
        (!self.session).then_some(self.anchor.as_str())
    }

    pub fn locate<'a>(&mut self, files: impl IntoIterator<Item = (&'a str, &'a str)>) {
        // The existing tree identifies rows by display path. Disambiguate
        // duplicates locally and keep the gateway's order for ID lookup.
        let mut seen = std::collections::HashSet::new();
        let mut selected = None;
        let mut first = None;
        self.paths.clear();
        for (id, path) in files {
            first.get_or_insert(id);
            if self.selected.as_deref() == Some(id) {
                selected = Some(self.paths.len());
            }
            let mut label = path.to_owned();
            let mut n = 1;
            while !seen.insert(label.clone()) {
                n += 1;
                label = format!("{path} ({n})");
            }
            self.paths.push(label);
        }
        if selected.is_none() {
            self.selected = first.map(str::to_owned);
            self.selected_collapsed = false;
        }
        self.focused_path = self.paths.get(selected.unwrap_or_default()).cloned();
    }
}
