use super::{App, Screen, Tab, Workbench};
use crate::app::AppTab;
use desktop_git_ui::page::WorkbenchView;
use desktop_i18n::I18n;

// The checkout, drafts, editors and in-flight requests belong to the project.
// Park only the view choices when another tab uses that same checkout.
#[derive(Default)]
pub(super) struct Content {
    show_editor: bool,
    show_all_files: bool,
    filter: String,
    search: Option<String>,
    pub(super) preview: Option<u64>,
    pub(super) focused_file: Option<String>,
    history: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Layout {
    pub(super) hidden: bool,
    pub(super) floating: bool,
    pub(super) width: Option<f32>,
    summary_hidden: bool,
}

impl Layout {
    fn for_tab(app: &App, tab: Tab) -> Self {
        let state = &app.git_workbench;
        if tab != state.tab {
            return state.inactive_layouts.get(&tab).copied().unwrap_or_default();
        }
        Self {
            hidden: state.panel_hidden,
            floating: app.layout_drag.git_files_floating,
            width: app.layout_drag.git_workbench_file_manager_width,
            summary_hidden: !state.git.show_git_diff_summary,
        }
    }
}

/// Split panes can display a tab while another tab owns the input focus.
#[derive(Clone, Copy)]
pub(super) struct Pane<'a> {
    pub(super) tab: Tab,
    pub(super) layout: Layout,
    pub(super) show_editor: bool,
    pub(super) show_all_files: bool,
    pub(super) filter: &'a str,
    pub(super) search: &'a Option<String>,
    pub(super) git: WorkbenchView<'a>,
}

impl<'a> Pane<'a> {
    pub(super) fn new(app: &'a App, tab: Tab) -> Self {
        let state = &app.git_workbench;
        let layout = Layout::for_tab(app, tab);
        if state.tab == tab {
            return Self {
                tab,
                layout,
                show_editor: state.show_editor,
                show_all_files: state.files.show_all_files,
                filter: &state.files.file_filter,
                search: &state.files.find.active_find_results_tab_id,
                git: WorkbenchView {
                    history: state.git.git_repository.history,
                    show_summary: !layout.summary_hidden,
                    focused_file: &state.git.git_focused_file,
                },
            };
        }
        let saved = state.files.inactive_tabs.get(&tab);
        Self {
            tab,
            layout,
            show_editor: saved.map_or(tab == Tab::Files, |view| view.show_editor),
            show_all_files: saved.map_or(tab == Tab::Files, |view| view.show_all_files),
            filter: saved.map_or("", |view| view.filter.as_str()),
            search: saved.map_or(&None, |view| &view.search),
            git: WorkbenchView {
                history: saved.is_some_and(|view| view.history),
                show_summary: !layout.summary_hidden,
                focused_file: saved.map_or(&None, |view| &view.focused_file),
            },
        }
    }
}

impl Workbench {
    pub(super) fn park_tab(&mut self) {
        self.files.inactive_tabs.insert(
            self.tab,
            Content {
                show_editor: self.show_editor,
                show_all_files: self.files.show_all_files,
                filter: std::mem::take(&mut self.files.file_filter),
                search: self.files.find.active_find_results_tab_id.take(),
                preview: self.files.active_preview_id,
                focused_file: self.git.git_focused_file.take(),
                history: self.git.git_repository.history,
            },
        );
    }

    pub(super) fn restore_tab(&mut self) {
        let content = self.files.inactive_tabs.remove(&self.tab).unwrap_or_else(|| Content {
            show_editor: self.tab == Tab::Files,
            show_all_files: self.tab == Tab::Files,
            ..Content::default()
        });
        self.show_editor = content.show_editor;
        self.files.show_all_files = content.show_all_files;
        self.files.file_filter = content.filter;
        if let Some(id) = content.preview
            && self.files.previews.iter().any(|preview| preview.id == id)
        {
            self.files.active_preview_id = Some(id);
        }
        self.files.find.active_find_results_tab_id = content
            .search
            .filter(|id| self.files.find.find_results_tabs.iter().any(|result| &result.id == id));
        self.git.git_focused_file = content.focused_file;
        self.git.git_repository.history = content.history;
    }
}

pub(super) fn select(app: &mut App, tab: Tab) {
    let previous = app.git_workbench.tab;
    if previous == tab {
        return;
    }
    let layout = Layout::for_tab(app, previous);
    let state = &mut app.git_workbench;
    state.inactive_layouts.insert(previous, layout);
    let next = state.inactive_layouts.remove(&tab).unwrap_or_default();
    state.panel_hidden = next.hidden;
    app.layout_drag.git_files_floating = next.floating;
    app.layout_drag.git_workbench_file_manager_width = next.width;
    state.git.show_git_diff_summary = !next.summary_hidden;
    state.project_picker_open = false;
    state.files.dismiss_menus();
    state.park_tab();
    state.tab = tab;
    state.restore_tab();
}

pub(super) fn open_tab(app: &mut App, tab: Tab) {
    if crate::app::resource_tabs::apps::switch_git(app, tab) {
        select(app, tab);
        return;
    }
    let nav = &mut app.navigation_tabs;
    if !nav.open_tabs.iter().any(|entry| entry.id == tab.id()) {
        nav.open_tabs.push(AppTab {
            id: tab.id().into(),
            title: I18n::new(app.general_settings.desktop_locale).__(tab.title()).into(),
            screen: Screen::GitWorkbench,
            project_path: None,
        });
    }
    nav.active_tab_id = Some(tab.id().into());
    nav.screen = Screen::GitWorkbench;
    app.navigation_panels.show_system_settings = false;
    select(app, tab);
}
