//! Main-tab selection and preview restoration.
use crate::components::top_bar::types::AppTab;
use crate::ui_types::Screen;
use desktop_editor::preview::PreviewTab;
use iced::widget::Id;
use iced::{Point, Task};
use std::collections::HashMap;
use std::ops::Range;

pub const EDITOR_TAB_ID: &str = "editor";
pub const WORK_RESOURCE_TAB_PREFIX: &str = "work-resource:";

pub fn parse_work_resource_tab_id(id: &str) -> Option<u64> {
    id.strip_prefix(WORK_RESOURCE_TAB_PREFIX)?.parse().ok()
}

#[derive(Debug, Clone, Copy)]
pub enum TabCloseScope {
    Left,
    Right,
    All,
}

pub fn is_closable_main_tab(id: &str) -> bool {
    id != "home" && !id.starts_with("find:")
}

#[derive(Clone)]
pub enum Message {
    GoHome,
    HomeAppsBarScrollChanged(f32),
    HomeAppsBarPrev,
    HomeAppsBarNext,
    TabSelected(String),
    TabClosed(String),
    CloseTabs(String, TabCloseScope),
    MoveTab(String, String),
    TabContextMenu(Option<(String, Point)>),
    TabHovered(Option<String>),
}
pub struct State {
    pub apps_search_query: String,
    pub home_recent_project_search: Option<String>,
    pub home_recent_project_menu: Option<(String, Point)>,
    pub project_path: Option<String>,
    pub project_preview_tabs: HashMap<String, Vec<PreviewTab>>,
    pub preview_tabs: Vec<PreviewTab>,
    /// Standalone editors parked while the current project owns `preview_tabs`.
    pub standalone_preview_tabs: Vec<PreviewTab>,
    pub standalone_preview_active_path: Option<String>,
    pub project_preview_active_path: HashMap<String, Option<String>>,
    pub active_preview_path: Option<String>,
    pub screen: Screen,
    pub active_tab_id: Option<String>,
    pub preview_tab_menu_path: Option<String>,
    pub preview_tab_menu_pos: Option<Point>,
    pub home_apps_bar_scroll_x: f32,
    pub home_apps_bar_scroll_id: Id,
    pub open_tabs: Vec<AppTab>,
    /// Project tabs restored from preferences have no runtime until selected.
    pub deferred_project_tabs: std::collections::HashSet<String>,
    pub hovered_tab_id: Option<String>,
}
pub enum Effect {
    GoHome { previous_project_path: Option<String> },
    TabSelected { id: String, previous_project_path: Option<String> },
    TabClosed { previous_project_path: Option<String> },
}
pub struct Update {
    pub task: Task<()>,
    pub effect: Option<Effect>,
}
pub fn update(
    app: &mut State,
    code_projects_menu_open: &mut bool,
    panels: &mut super::settings::State,
    message: Message,
) -> Update {
    let previous_project_path = app.project_path.clone();
    let effect = match &message {
        Message::GoHome => Some(Effect::GoHome { previous_project_path }),
        Message::TabSelected(id) => {
            Some(Effect::TabSelected { id: id.clone(), previous_project_path })
        }
        Message::TabClosed(_) | Message::CloseTabs(..) => {
            Some(Effect::TabClosed { previous_project_path })
        }
        _ => None,
    };
    let task = match message {
        Message::GoHome => {
            panels.close_menu();
            app.switch_preview_project(None);
            app.screen = Screen::Home;
            app.active_tab_id = Some("home".to_string());
            app.remember_standalone_selection();
            app.preview_tab_menu_path = None;
            app.preview_tab_menu_pos = None;
            Task::none()
        }
        Message::HomeAppsBarScrollChanged(x) => {
            app.home_apps_bar_scroll_x = x;
            Task::none()
        }
        Message::HomeAppsBarPrev => {
            let x = (app.home_apps_bar_scroll_x - 0.25).max(0.0);
            app.home_apps_bar_scroll_x = x;
            iced::widget::operation::snap_to(
                app.home_apps_bar_scroll_id.clone(),
                iced::widget::scrollable::RelativeOffset { x: Some(x), y: None },
            )
        }
        Message::HomeAppsBarNext => {
            let x = (app.home_apps_bar_scroll_x + 0.25).min(1.0);
            app.home_apps_bar_scroll_x = x;
            iced::widget::operation::snap_to(
                app.home_apps_bar_scroll_id.clone(),
                iced::widget::scrollable::RelativeOffset { x: Some(x), y: None },
            )
        }
        Message::TabSelected(id) => {
            panels.tab_context_menu = None;
            *code_projects_menu_open = false;
            app.select_tab(id);
            Task::none()
        }
        Message::TabClosed(id) => {
            panels.tab_context_menu = None;
            if let Some(index) = app.open_tabs.iter().position(|tab| tab.id == id) {
                app.close_tabs(index..index + 1, false);
            }
            Task::none()
        }
        Message::CloseTabs(id, scope) => {
            panels.tab_context_menu = None;
            if is_closable_main_tab(&id)
                && let Some(target) = app.open_tabs.iter().position(|tab| tab.id == id)
            {
                let end = app.open_tabs.len();
                let range = match scope {
                    TabCloseScope::Left => 0..target,
                    TabCloseScope::Right => target + 1..end,
                    TabCloseScope::All => 0..end,
                };
                app.close_tabs(range, true);
            }
            Task::none()
        }
        Message::MoveTab(id, target) => {
            panels.close_menu();
            app.move_tab(&id, &target);
            Task::none()
        }
        Message::TabContextMenu(menu) => {
            if let Some((id, position)) = menu {
                if is_closable_main_tab(&id) && app.open_tabs.iter().any(|tab| tab.id == id) {
                    panels.close_menu();
                    panels.tab_context_menu = Some((id, position));
                }
            } else {
                panels.tab_context_menu = None;
            }
            Task::none()
        }
        Message::TabHovered(id) => {
            app.hovered_tab_id = id;
            Task::none()
        }
    };
    Update { task, effect }
}

impl State {
    /// Move to the target's slot without moving Home or internal search entries.
    fn move_tab(&mut self, id: &str, target: &str) {
        if id == target || !is_closable_main_tab(id) || !is_closable_main_tab(target) {
            return;
        }
        let index = |id: &str| self.open_tabs.iter().position(|tab| tab.id == id);
        let (Some(from), Some(to)) = (index(id), index(target)) else { return };
        let mut current = from;
        for offset in 1..=from.abs_diff(to) {
            let next = if from < to { from + offset } else { from - offset };
            if is_closable_main_tab(&self.open_tabs[next].id) {
                self.open_tabs.swap(current, next);
                current = next;
            }
        }
        self.hovered_tab_id = None;
    }

    pub fn standalone_preview_document(&self) -> Option<&PreviewTab> {
        let (tabs, active) = if self.project_path.is_some() {
            (&self.standalone_preview_tabs, self.standalone_preview_active_path.as_deref())
        } else {
            (
                &self.preview_tabs,
                self.active_preview_path.as_deref()
                    .or(self.standalone_preview_active_path.as_deref()),
            )
        };
        active.and_then(|path| tabs.iter().find(|tab| tab.path == path)).or_else(|| tabs.last())
    }

    fn close_tabs(&mut self, range: Range<usize>, main_only: bool) {
        let mut index = 0;
        let mut closed_active = false;
        self.open_tabs.retain(|tab| {
            let close = range.contains(&index) && (!main_only || is_closable_main_tab(&tab.id));
            index += 1;
            if close {
                self.deferred_project_tabs.remove(&tab.id);
                closed_active |= self.active_tab_id.as_ref() == Some(&tab.id);
                if self.hovered_tab_id.as_ref() == Some(&tab.id) {
                    self.hovered_tab_id = None;
                }
            }
            !close
        });
        if closed_active {
            if let Some(last_tab) =
                self.open_tabs.iter().rfind(|tab| !main_only || !tab.id.starts_with("find:"))
            {
                self.select_tab(last_tab.id.clone());
            } else {
                self.active_tab_id = None;
                self.screen = Screen::Home;
            }
        }
    }

    fn select_tab(&mut self, id: String) {
        if let Some(tab) = self.open_tabs.iter().find(|tab| tab.id == id) {
            let screen = tab.screen;
            let project = tab.project_path.clone();
            if project.is_some()
                || parse_work_resource_tab_id(&id).is_some()
                || id == EDITOR_TAB_ID
                || id == "home"
            {
                self.switch_preview_project(project);
            }
            self.screen = screen;
            if id == EDITOR_TAB_ID {
                self.active_preview_path =
                    self.standalone_preview_document().map(|tab| tab.path.clone());
                self.preview_tab_menu_path = None;
                self.preview_tab_menu_pos = None;
            } else if id == "home" {
                self.remember_standalone_selection();
                self.preview_tab_menu_path = None;
                self.preview_tab_menu_pos = None;
            }
        }
        self.active_tab_id = Some(id);
    }

    fn remember_standalone_selection(&mut self) {
        if let Some(path) = self.active_preview_path.take() {
            self.standalone_preview_active_path = Some(path);
        }
    }

    pub fn show_project(&mut self) {
        self.screen = Screen::Project;
    }
}
