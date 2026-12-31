#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileTarget {
    NewTab(u64),
    Preview,
    #[cfg(not(target_arch = "wasm32"))]
    Checkout(u64),
}

#[derive(Debug, Clone)]
pub enum SearchMessage {
    Ignore,
    Open,
    OpenFiles(FileTarget),

    InputChanged(String),

    Navigate { down: bool },
    SelectCurrent,

    Toggle(bool),

    SelectProject(String),

    SelectFile(String),

    SelectSession(String),
}

#[derive(Debug, Default)]
pub struct State {
    pub search_text: String,
    pub show_search_overlay: bool,
    pub selected_result: Option<usize>,
    pub file_target: Option<FileTarget>,
    pub results_cache: crate::components::search_panel::SearchResultsCache,
}

impl State {
    pub fn dismiss(&mut self) {
        self.show_search_overlay = false;
        self.selected_result = None;
        self.file_target = None;
        self.results_cache.invalidate();
    }

    pub fn navigate(&mut self, down: bool, count: usize) -> Option<usize> {
        self.selected_result = count.checked_sub(1).map(|last| {
            match (self.selected_result.filter(|&index| index <= last), down) {
                (Some(index), true) => (index + 1).min(last),
                (Some(index), false) => index.saturating_sub(1),
                (None, true) => 0,
                (None, false) => last,
            }
        });
        self.selected_result
    }

    #[allow(clippy::too_many_arguments)]
    pub fn refresh_results(
        &mut self,
        projects_version: u64,
        projects: &[String],
        sessions_version: u64,
        sessions: &[session_info::Info],
        previews: &std::collections::HashMap<String, String>,
        title: impl Fn(&session_info::Info) -> String,
    ) -> bool {
        if self.file_target.is_some() {
            self.results_cache.invalidate();
            return false;
        }
        self.results_cache.refresh(
            &self.search_text,
            projects_version,
            projects,
            sessions_version,
            sessions,
            previews,
            title,
        )
    }

    pub fn cached_projects(&self) -> &[String] {
        self.results_cache.projects()
    }

    pub fn cached_project_refs(&self) -> Vec<&str> {
        self.results_cache.project_refs()
    }

    pub fn cached_sessions(&self) -> &[crate::components::search_panel::SessionSearchMatch] {
        self.results_cache.sessions()
    }
}

pub enum Effect {
    None,
    RefreshFiles { focus: bool },
    Navigate { down: bool },
    SelectCurrent,
    OpenProject(String),
    OpenFile { path: String, target: Option<FileTarget> },
    OpenSession(String),
}

pub fn update(state: &mut State, message: SearchMessage) -> Effect {
    match message {
        SearchMessage::Ignore => Effect::None,
        SearchMessage::Open | SearchMessage::OpenFiles(_) => {
            state.search_text.clear();
            state.show_search_overlay = true;
            state.selected_result = None;
            state.file_target = match message {
                SearchMessage::OpenFiles(target) => Some(target),
                _ => None,
            };
            state.results_cache.invalidate();
            Effect::RefreshFiles { focus: true }
        }
        SearchMessage::InputChanged(value) => {
            state.search_text = value;
            state.selected_result = None;
            Effect::RefreshFiles { focus: false }
        }
        SearchMessage::Navigate { down } if state.show_search_overlay => Effect::Navigate { down },
        SearchMessage::SelectCurrent if state.show_search_overlay => Effect::SelectCurrent,
        SearchMessage::Navigate { .. } | SearchMessage::SelectCurrent => Effect::None,
        SearchMessage::Toggle(true) => {
            state.show_search_overlay = true;
            state.selected_result = None;
            Effect::None
        }
        SearchMessage::Toggle(false) => {
            state.dismiss();
            Effect::None
        }
        SearchMessage::SelectProject(_) | SearchMessage::SelectSession(_)
            if state.file_target.is_some() =>
        {
            Effect::None
        }
        SearchMessage::SelectProject(path) => {
            state.dismiss();
            Effect::OpenProject(path)
        }
        SearchMessage::SelectFile(path) => {
            let target = state.file_target;
            state.dismiss();
            Effect::OpenFile { path, target }
        }
        SearchMessage::SelectSession(id) => {
            state.dismiss();
            Effect::OpenSession(id)
        }
    }
}

#[cfg(test)]
mod tests;
