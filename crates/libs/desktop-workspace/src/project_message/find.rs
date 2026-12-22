use desktop_file_tree::state::{
    FindInFolderMatch, FindInFolderTab, ReplaceAction, ReplaceState, find_results_page_bounds,
};
use iced::widget::text_editor;
use iced::{Task, task};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
#[derive(Debug, Clone)]
pub enum FindMessage {
    FileTreeFindScopeChanged(String, String),
    FileTreeFindQueryEditorAction(String, text_editor::Action),
    FileTreeFindReplaceEditorAction(String, text_editor::Action),
    FileTreeFindCaseSensitiveToggled(String, bool),
    FileTreeFindWholeWordToggled(String, bool),
    FileTreeFindRegexToggled(String, bool),
    FileTreeFindQueryChanged(String, String),
    FileTreeFindReplacementChanged(String, String),
    FileTreeFindToggleReplace(String),
    FileTreeFindToggleMultiline(String),
    FileTreeFindCaseSensitiveShortcut,
    FileTreeFindWholeWordShortcut,
    FileTreeFindRegexShortcut,
    FileTreeFindResultsPageChanged(String, usize),
    FileTreeFindRun(String),
    FileTreeFindCancel(String),
    FileTreeFindReplace(String, ReplaceAction),
    FileTreeFindRefreshActive,
    FileTreeFindInProject,
    FileTreeReplaceInProject,
    FileTreeFindCompleted {
        request_id: Option<u64>,
        tab_id: String,
        title: String,
        scope_path: String,
        query: String,
        replace_text: String,
        case_sensitive: bool,
        whole_word: bool,
        use_regex: bool,
        matches: Vec<FindInFolderMatch>,
        error: Option<String>,
        localized_error: Option<desktop_i18n::input::Feedback>,
        limit_reached: bool,
    },
    FileTreeFindMatchSelected {
        path: String,
        line: usize,
        column: usize,
    },
    FileTreeFindTabSelected(String),
    FileTreeFindTabClosed(String),
    FileTreeFindTabRightClicked(String, f32, f32),
    FileTreeFindTabMenuClose,
    FileTreeFindTabMenuCloseLeft(String),
    FileTreeFindTabMenuCloseRight(String),
    FileTreeFindTabMenuCloseAll,
}
#[derive(Debug, Default)]
pub struct FindState {
    pub find_results_tabs: Vec<FindInFolderTab>,
    pub active_find_results_tab_id: Option<String>,
    pub find_results_tab_menu_id: Option<String>,
    pub find_results_tab_menu_pos: Option<iced::Point>,
    searches: HashMap<String, (u64, task::Handle)>,
    next_request_id: u64,
    effects: Vec<FindEffect>,
}
#[derive(Debug)]
pub enum FindEffect {
 None,
 Open { id: String, count: usize },
 Close { id: String, closing_active_find: bool, active_find: Option<String> },
 Preview { path: String, line: usize, column: usize },
 Search {
     request_id: u64,
     tab_id: String,
     title: String,
     scope_path: String,
     query: String,
     replace_text: String,
     case_sensitive: bool,
     whole_word: bool,
     use_regex: bool,
     files: Vec<String>,
 },
 Replace {
     tab_id: String,
     root: String,
     matches: Vec<FindInFolderMatch>,
     replacement: String,
 },
 ShowFileManager,
}
use runtime_time::now_ms;
const FIND_SCOPE_ERROR: &str = "作用域必须是项目内的相对路径";

fn dismiss_find_tab_menu(app: &mut FindState) {
    app.find_results_tab_menu_id = None;
    app.find_results_tab_menu_pos = None;
}

fn close_find_results_tab(app: &mut FindState, id: &str) {
    if app.find_results_tabs.iter().any(|t| t.id == id && t.replace_state == ReplaceState::Running) {
        return;
    }
    app.searches.remove(id);
    let closing_active_find = app.active_find_results_tab_id.as_deref() == Some(id);
    app.find_results_tabs.retain(|tab| tab.id != id);
    if closing_active_find {
        app.active_find_results_tab_id = app.find_results_tabs.last().map(|tab| tab.id.clone());
    }
    app.effects.push(FindEffect::Close {
        id: id.to_owned(),
        closing_active_find,
        active_find: app.active_find_results_tab_id.clone(),
    });
    if app.find_results_tab_menu_id.as_deref() == Some(id) {
        dismiss_find_tab_menu(app);
    }
}

pub fn resolve_find_scope_path(project_root: &str, input: &str) -> Result<String, &'static str> {
    let normalized = input.trim().replace('\\', "/");
    if normalized.is_empty() {
        return Ok(project_root.to_string());
    }

    let path = Path::new(&normalized);
    let looks_like_windows_absolute =
        normalized.as_bytes().get(1) == Some(&b':') && normalized.as_bytes().get(2) == Some(&b'/');
    if path.is_absolute() || looks_like_windows_absolute {
        return Err(FIND_SCOPE_ERROR);
    }

    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(FIND_SCOPE_ERROR);
            }
        }
    }

    Ok(Path::new(project_root).join(relative).to_string_lossy().into_owned())
}

fn invalidate_results(tab: &mut FindInFolderTab, searches: &mut HashMap<String, (u64, task::Handle)>) {
    searches.remove(&tab.id);
    tab.running = false;
    tab.matches.clear();
    tab.limit_reached = false;
    tab.results_page = 0;
    if tab.replace_state != ReplaceState::Running {
        tab.replace_state = ReplaceState::Unavailable;
    }
}

fn update(app: &mut FindState, project_path: Option<&str>, files: Vec<String>, message: FindMessage) -> Option<FindEffect> {
    match message {
        FindMessage::FileTreeFindScopeChanged(tab_id, value) => {
            let Some(project_root) = project_path.map(str::to_owned) else {
                return Some(FindEffect::None);
            };
            let resolved = resolve_find_scope_path(&project_root, &value);
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|tab| tab.id == tab_id) {
                invalidate_results(tab, &mut app.searches);
                match resolved {
                    Ok(scope_path) => {
                        tab.scope_path = scope_path;
                        tab.error = None;
                        tab.localized_error = None;
                    }
                    Err(error) => {
                        tab.error = Some(error.to_string());
                        tab.localized_error =
                            Some(desktop_i18n::input::Feedback::new(error, vec![]));
                    }
                }
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindQueryChanged(id, value) => {
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == id)
                && tab.query_input != value
            {
                invalidate_results(tab, &mut app.searches);
                tab.query_editor = text_editor::Content::with_text(&value);
                tab.query_input = value;
                tab.error = None;
                tab.localized_error = None;
            }
            Some(FindEffect::None)
        }
        FindMessage::FileTreeFindReplacementChanged(id, value) => {
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == id)
                && tab.replace_input != value
            {
                if tab.replace_state == ReplaceState::Confirming {
                    tab.replace_state = ReplaceState::Ready;
                }
                tab.replace_editor = text_editor::Content::with_text(&value);
                tab.replace_input = value;
            }
            Some(FindEffect::None)
        }
        FindMessage::FileTreeFindQueryEditorAction(tab_id, action) => {
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id) {
                tab.query_editor.perform(action);
                let value = tab.query_editor.text();
                if tab.query_input != value {
                    invalidate_results(tab, &mut app.searches);
                    tab.query_input = value;
                }
                tab.error = None;
                tab.localized_error = None;
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindReplaceEditorAction(tab_id, action) => {
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id) {
                tab.replace_editor.perform(action);
                let value = tab.replace_editor.text();
                if tab.replace_input != value && tab.replace_state == ReplaceState::Confirming {
                    tab.replace_state = ReplaceState::Ready;
                }
                tab.replace_input = value;
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindCaseSensitiveToggled(tab_id, v) => {
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id) {
                invalidate_results(tab, &mut app.searches);
                tab.case_sensitive = v;
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindWholeWordToggled(tab_id, v) => {
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id) {
                invalidate_results(tab, &mut app.searches);
                tab.whole_word = v;
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindToggleReplace(id) => {
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == id) {
                tab.show_replace = !tab.show_replace;
                if !tab.show_replace && tab.replace_state == ReplaceState::Confirming {
                    tab.replace_state = ReplaceState::Ready;
                }
            }
            Some(FindEffect::None)
        }
        FindMessage::FileTreeFindToggleMultiline(id) => {
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == id) {
                tab.multiline = !tab.multiline;
            }
            Some(FindEffect::None)
        }
        FindMessage::FileTreeFindRegexToggled(tab_id, v) => {
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id) {
                invalidate_results(tab, &mut app.searches);
                tab.use_regex = v;
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindCaseSensitiveShortcut => {
            if let Some(tab_id) = app.active_find_results_tab_id.as_deref()
                && let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id)
            {
                invalidate_results(tab, &mut app.searches);
                tab.case_sensitive = !tab.case_sensitive;
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindWholeWordShortcut => {
            if let Some(tab_id) = app.active_find_results_tab_id.as_deref()
                && let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id)
            {
                invalidate_results(tab, &mut app.searches);
                tab.whole_word = !tab.whole_word;
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindRegexShortcut => {
            if let Some(tab_id) = app.active_find_results_tab_id.as_deref()
                && let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id)
            {
                invalidate_results(tab, &mut app.searches);
                tab.use_regex = !tab.use_regex;
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindResultsPageChanged(tab_id, requested_page) => {
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id) {
                let (_, page, _) = find_results_page_bounds(tab.matches.len(), requested_page);
                tab.results_page = page;
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindRun(tab_id) => {
            let Some(tab) = app.find_results_tabs.iter_mut().find(|tab| tab.id == tab_id) else {
                return Some(FindEffect::None);
            };
            if tab.running || tab.replace_state == ReplaceState::Running {
                return Some(FindEffect::None);
            }
            tab.replace_state = ReplaceState::Unavailable;
            let query = tab.query_input.trim().to_string();
            if query.is_empty() {
                tab.error = Some("请输入查找关键字".to_string());
                tab.localized_error =
                    Some(desktop_i18n::input::Feedback::new("请输入查找关键字", vec![]));
                return Some(FindEffect::None);
            }

            tab.running = true;
            tab.error = None;
            tab.localized_error = None;
            tab.limit_reached = false;
            app.next_request_id = app.next_request_id.wrapping_add(1);
            Some(FindEffect::Search {
                request_id: app.next_request_id,
                tab_id,
                title: format!("查找: {query}"),
                scope_path: tab.scope_path.clone(),
                query,
                replace_text: tab.replace_input.clone(),
                case_sensitive: tab.case_sensitive,
                whole_word: tab.whole_word,
                use_regex: tab.use_regex,
                files,
            })
        }

        FindMessage::FileTreeFindReplace(tab_id, action) => {
            let Some(tab) = app.find_results_tabs.iter_mut().find(|tab| tab.id == tab_id) else {
                return Some(FindEffect::None);
            };
            match action {
                ReplaceAction::Request if tab.needs_replace_search() => {
                    let effect = update(
                        app, project_path, files, FindMessage::FileTreeFindRun(tab_id.clone()),
                    );
                    if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id)
                        && tab.running
                    {
                        tab.replace_state = ReplaceState::Searching;
                    }
                    return effect;
                }
                ReplaceAction::Request if tab.can_replace() => {
                    tab.replace_state = ReplaceState::Confirming;
                }
                ReplaceAction::Cancel if tab.replace_state == ReplaceState::Confirming => {
                    tab.replace_state = ReplaceState::Ready;
                }
                ReplaceAction::Confirm
                    if tab.replace_state == ReplaceState::Confirming
                        && tab.can_replace()
                        && app.active_find_results_tab_id.as_deref() == Some(&tab_id) =>
                {
                    let Some(root) = project_path.filter(|root| !root.is_empty()) else {
                        return Some(FindEffect::None);
                    };
                    tab.replace_state = ReplaceState::Running;
                    return Some(FindEffect::Replace {
                        tab_id,
                        root: root.to_owned(),
                        matches: std::mem::take(&mut tab.matches),
                        replacement: tab.replace_input.clone(),
                    });
                }
                ReplaceAction::Finished(result) if tab.replace_state == ReplaceState::Running => {
                    tab.replace_state = ReplaceState::Unavailable;
                    match result {
                        Ok(count) => {
                            let effect = update(
                                app, project_path, files, FindMessage::FileTreeFindRun(tab_id.clone()),
                            );
                            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id) {
                                tab.replace_state = ReplaceState::Completed(count);
                            }
                            return effect;
                        }
                        Err(error) => {
                            tab.error = Some(error.fallback.clone());
                            tab.localized_error = Some(error);
                        }
                    }
                }
                _ => {}
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindCancel(tab_id) => {
            app.searches.remove(&tab_id);
            if let Some(tab) = app.find_results_tabs.iter_mut().find(|tab| tab.id == tab_id) {
                tab.running = false;
                if tab.replace_state != ReplaceState::Running {
                    tab.replace_state = ReplaceState::Unavailable;
                }
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindRefreshActive => {
            let Some(tab_id) = app.active_find_results_tab_id.clone() else {
                return Some(FindEffect::None);
            };
            update(app, project_path, files, FindMessage::FileTreeFindRun(tab_id))
        }

        FindMessage::FileTreeFindInProject | FindMessage::FileTreeReplaceInProject => {
            let Some(scope_path) = project_path.map(str::to_owned) else {
                return Some(FindEffect::None);
            };

            let tab_id = format!("{}", now_ms());

            app.open_scope(scope_path, tab_id.clone());

            app.effects.push(FindEffect::ShowFileManager);

            Some(FindEffect::Open { id: tab_id, count: app.find_results_tabs.len() })
        }

        FindMessage::FileTreeFindCompleted {
            request_id,
            tab_id,
            title,
            scope_path,
            query,
            replace_text,
            case_sensitive,
            whole_word,
            use_regex,
            matches,
            error,
            localized_error,
            limit_reached,
        } => {
            if let Some(request_id) = request_id
                && app.searches.get(&tab_id).is_none_or(|(id, _)| *id != request_id)
            {
                return Some(FindEffect::None);
            }
            app.searches.remove(&tab_id);

            if let Some(tab) = app.find_results_tabs.iter_mut().find(|t| t.id == tab_id) {
                if tab.replace_state == ReplaceState::Running {
                    return Some(FindEffect::None);
                }
                let confirm_after_search = tab.replace_state == ReplaceState::Searching
                    && tab.show_replace
                    && tab.replace_input == replace_text
                    && app.active_find_results_tab_id.as_deref() == Some(tab_id.as_str());
                if error.is_some() {
                    tab.replace_state = ReplaceState::Unavailable;
                } else if !matches!(tab.replace_state, ReplaceState::Completed(_)) {
                    tab.replace_state = ReplaceState::Ready;
                }
                tab.title = title;
                tab.scope_path = scope_path;
                tab.query = query;
                tab.replace_text = replace_text;
                tab.case_sensitive = case_sensitive;
                tab.whole_word = whole_word;
                tab.use_regex = use_regex;
                tab.running = false;
                tab.error = error;
                tab.localized_error = localized_error;
                tab.limit_reached = limit_reached;
                tab.results_page = 0;

                if tab.error.is_none() {
                    tab.matches = matches;
                    if confirm_after_search && tab.can_replace() {
                        tab.replace_state = ReplaceState::Confirming;
                    }
                }
            } else {
                app.find_results_tabs.push(FindInFolderTab {
                    id: tab_id.clone(),
                    title,
                    scope_path,
                    query_input: query.clone(),
                    replace_input: replace_text.clone(),
                    show_replace: true,
                    multiline: true,
                    query_editor: text_editor::Content::with_text(&query),
                    replace_editor: text_editor::Content::with_text(&replace_text),
                    query,
                    replace_text,
                    replace_state: ReplaceState::Ready,
                    case_sensitive,
                    whole_word,
                    use_regex,
                    running: false,
                    error,
                    limit_reached,
                    matches,
                    localized_error,
                    results_page: 0,
                });
            }

            if request_id.is_some()
                && app.active_find_results_tab_id.as_deref() != Some(tab_id.as_str())
            {
                return Some(FindEffect::None);
            }

            app.active_find_results_tab_id = Some(tab_id.clone());

            app.effects.push(FindEffect::ShowFileManager);

            Some(FindEffect::Open { id: tab_id, count: app.find_results_tabs.len() })
        }

        FindMessage::FileTreeFindMatchSelected { path, line, column } => {
            Some(FindEffect::Preview { path, line, column })
        }

        FindMessage::FileTreeFindTabSelected(id) => {
            if app.find_results_tabs.iter().any(|tab| {
                tab.running && app.active_find_results_tab_id.as_deref() == Some(tab.id.as_str())
            }) {
                return Some(FindEffect::None);
            }

            if id.is_empty() {
                app.active_find_results_tab_id = None;
            } else {
                app.active_find_results_tab_id = Some(id);

                app.effects.push(FindEffect::ShowFileManager);
            }
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindTabRightClicked(id, x, y) => {
            app.find_results_tab_menu_id = Some(id);
            app.find_results_tab_menu_pos = Some(iced::Point::new(x, y));
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindTabMenuClose => {
            dismiss_find_tab_menu(app);
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindTabMenuCloseLeft(id) => {
            let Some(position) = app.find_results_tabs.iter().position(|tab| tab.id == id) else {
                dismiss_find_tab_menu(app);
                return Some(FindEffect::None);
            };
            let ids = app.find_results_tabs[..position]
                .iter()
                .map(|tab| tab.id.clone())
                .collect::<Vec<_>>();
            for tab_id in ids {
                close_find_results_tab(app, &tab_id);
            }
            dismiss_find_tab_menu(app);
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindTabMenuCloseRight(id) => {
            let Some(position) = app.find_results_tabs.iter().position(|tab| tab.id == id) else {
                dismiss_find_tab_menu(app);
                return Some(FindEffect::None);
            };
            let ids = app.find_results_tabs[position.saturating_add(1)..]
                .iter()
                .map(|tab| tab.id.clone())
                .collect::<Vec<_>>();
            for tab_id in ids {
                close_find_results_tab(app, &tab_id);
            }
            dismiss_find_tab_menu(app);
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindTabMenuCloseAll => {
            let ids = app.find_results_tabs.iter().map(|tab| tab.id.clone()).collect::<Vec<_>>();
            for tab_id in ids {
                close_find_results_tab(app, &tab_id);
            }
            dismiss_find_tab_menu(app);
            Some(FindEffect::None)
        }

        FindMessage::FileTreeFindTabClosed(id) => {
            close_find_results_tab(app, &id);
            Some(FindEffect::None)
        }

    }
}


pub fn handle(state: &mut FindState, project_path: Option<&str>, files: Vec<String>, message: FindMessage) -> Vec<FindEffect> {
 if let Some(effect) = update(state, project_path, files, message) { state.effects.push(effect); }
 std::mem::take(&mut state.effects)
}

#[cfg(test)]
#[path = "find_tests.rs"]
mod find_tests;

impl FindState {
    pub fn track_search<T: 'static>(
        &mut self,
        tab_id: String,
        request_id: u64,
        task: Task<T>,
    ) -> Task<T> {
        let (task, handle) = task.abortable();
        self.searches.insert(tab_id, (request_id, handle.abort_on_drop()));
        task
    }

    pub fn open_scope(&mut self, scope_path: String, tab_id: String) {
            self.find_results_tabs.push(FindInFolderTab {
                id: tab_id.clone(),
                title: "查找".to_string(),
                scope_path,
                query_input: String::new(),
                replace_input: String::new(),
                show_replace: true,
                multiline: true,
                query_editor: text_editor::Content::new(),
                replace_editor: text_editor::Content::new(),
                query: String::new(),
                replace_state: ReplaceState::Unavailable,
                replace_text: String::new(),
                case_sensitive: false,
                whole_word: false,
                use_regex: false,
                running: false,
                error: None,
                limit_reached: false,
                matches: Vec::new(),
                localized_error: None,
                results_page: 0,
            });

            self.active_find_results_tab_id = Some(tab_id.clone());

    }
}

impl<P, H, U> TryFrom<super::message::ProjectMessage<P, H, U>> for FindMessage {
    type Error = ();
    fn try_from(message: super::message::ProjectMessage<P, H, U>) -> Result<Self, Self::Error> {
        Ok(match message {
        super::message::ProjectMessage::FileTreeFindScopeChanged(v0, v1) => {
            FindMessage::FileTreeFindScopeChanged(v0, v1)
        }
        super::message::ProjectMessage::FileTreeFindQueryEditorAction(v0, v1) => {
            FindMessage::FileTreeFindQueryEditorAction(v0, v1)
        }
        super::message::ProjectMessage::FileTreeFindReplaceEditorAction(v0, v1) => {
            FindMessage::FileTreeFindReplaceEditorAction(v0, v1)
        }
        super::message::ProjectMessage::FileTreeFindCaseSensitiveToggled(v0, v1) => {
            FindMessage::FileTreeFindCaseSensitiveToggled(v0, v1)
        }
        super::message::ProjectMessage::FileTreeFindWholeWordToggled(v0, v1) => {
            FindMessage::FileTreeFindWholeWordToggled(v0, v1)
        }
        super::message::ProjectMessage::FileTreeFindQueryChanged(id, value) => FindMessage::FileTreeFindQueryChanged(id, value),
        super::message::ProjectMessage::FileTreeFindReplacementChanged(id, value) => FindMessage::FileTreeFindReplacementChanged(id, value),
        super::message::ProjectMessage::FileTreeFindToggleReplace(id) => FindMessage::FileTreeFindToggleReplace(id),
        super::message::ProjectMessage::FileTreeFindToggleMultiline(id) => FindMessage::FileTreeFindToggleMultiline(id),
        super::message::ProjectMessage::FileTreeFindRegexToggled(v0, v1) => {
            FindMessage::FileTreeFindRegexToggled(v0, v1)
        }
        super::message::ProjectMessage::FileTreeFindCaseSensitiveShortcut => {
            FindMessage::FileTreeFindCaseSensitiveShortcut
        }
        super::message::ProjectMessage::FileTreeFindWholeWordShortcut => FindMessage::FileTreeFindWholeWordShortcut,
        super::message::ProjectMessage::FileTreeFindRegexShortcut => FindMessage::FileTreeFindRegexShortcut,
        super::message::ProjectMessage::FileTreeFindResultsPageChanged(v0, v1) => {
            FindMessage::FileTreeFindResultsPageChanged(v0, v1)
        }
        super::message::ProjectMessage::FileTreeFindRun(v0) => FindMessage::FileTreeFindRun(v0),
        super::message::ProjectMessage::FileTreeFindReplace(id, action) => {
            FindMessage::FileTreeFindReplace(id, action)
        }
        super::message::ProjectMessage::FileTreeFindCancel(v0) => FindMessage::FileTreeFindCancel(v0),
        super::message::ProjectMessage::FileTreeFindRefreshActive => FindMessage::FileTreeFindRefreshActive,
        super::message::ProjectMessage::FileTreeFindInProject => FindMessage::FileTreeFindInProject,
        super::message::ProjectMessage::FileTreeReplaceInProject => FindMessage::FileTreeReplaceInProject,
        super::message::ProjectMessage::FileTreeFindCompleted {
            request_id,
            tab_id,
            title,
            scope_path,
            query,
            replace_text,
            case_sensitive,
            whole_word,
            use_regex,
            matches,
            error,
            localized_error,
            limit_reached,
        } => FindMessage::FileTreeFindCompleted {
            request_id,
            tab_id,
            title,
            scope_path,
            query,
            replace_text,
            case_sensitive,
            whole_word,
            use_regex,
            matches,
            error,
            localized_error,
            limit_reached,
        },
        super::message::ProjectMessage::FileTreeFindMatchSelected { path, line, column } => {
            FindMessage::FileTreeFindMatchSelected { path, line, column }
        }
        super::message::ProjectMessage::FileTreeFindTabSelected(v0) => FindMessage::FileTreeFindTabSelected(v0),
        super::message::ProjectMessage::FileTreeFindTabClosed(v0) => FindMessage::FileTreeFindTabClosed(v0),
        super::message::ProjectMessage::FileTreeFindTabRightClicked(v0, v1, v2) => {
            FindMessage::FileTreeFindTabRightClicked(v0, v1, v2)
        }
        super::message::ProjectMessage::FileTreeFindTabMenuClose => FindMessage::FileTreeFindTabMenuClose,
        super::message::ProjectMessage::FileTreeFindTabMenuCloseLeft(v0) => {
            FindMessage::FileTreeFindTabMenuCloseLeft(v0)
        }
        super::message::ProjectMessage::FileTreeFindTabMenuCloseRight(v0) => {
            FindMessage::FileTreeFindTabMenuCloseRight(v0)
        }
        super::message::ProjectMessage::FileTreeFindTabMenuCloseAll => FindMessage::FileTreeFindTabMenuCloseAll,
        _ => return Err(()),
        })
    }
}
