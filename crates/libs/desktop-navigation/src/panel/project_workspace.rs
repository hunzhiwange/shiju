//! Project activation owns tab and preview bookkeeping; runtime resources stay in the host.
use super::tabs::State;
use crate::components::top_bar::types::AppTab;
use crate::ui_types::Screen;

fn project_path(tab: &AppTab) -> Option<&str> {
    let path = tab.project_path.as_deref()?;
    (tab.screen == Screen::Project && tab.id.strip_prefix("project_") == Some(path)).then_some(path)
}

impl State {
    pub fn open_project_paths(&self) -> impl Iterator<Item = &str> {
        self.open_tabs.iter().filter_map(project_path)
    }

    /// Returns whether the active project tab was removed on a gateway change.
    pub fn clear_project_tabs(&mut self) -> bool {
        let mut removed_active = false;
        self.open_tabs.retain(|tab| {
            if project_path(tab).is_none() {
                return true;
            }
            removed_active |= self.active_tab_id.as_ref() == Some(&tab.id);
            false
        });
        self.deferred_project_tabs.clear();
        self.hovered_tab_id = None;
        removed_active
    }

    pub fn restore_project_tabs(&mut self, paths: &[serde_json::Value]) {
        for path in paths.iter().filter_map(serde_json::Value::as_str) {
            if path.trim().is_empty() || path.contains('\0') {
                continue;
            }
            let (id, added) = self.ensure_project_tab(path);
            if added {
                self.deferred_project_tabs.insert(id);
            }
        }
    }

    fn ensure_project_tab(&mut self, path: &str) -> (String, bool) {
        let (id, title) = desktop_workspace::projects::project_tab(path);
        let added = !self.open_tabs.iter().any(|tab| tab.id == id);
        if added {
            self.open_tabs.push(AppTab {
                id: id.clone(),
                title,
                screen: Screen::Project,
                project_path: Some(path.to_owned()),
            });
        }
        (id, added)
    }

    /// Returns the previous path and whether a project tab was added.
    pub fn begin_project(&mut self, path: &str) -> (Option<String>, bool) {
        let path = path.to_string();
        // 如果 Apps 中间页标签存在，则移除
        if let Some(pos) = self.open_tabs.iter().position(|t| t.id == "apps") {
            self.open_tabs.remove(pos);
        }
        // 创建或切换到项目标签页
        let (tab_id, added) = self.ensure_project_tab(&path);
        self.deferred_project_tabs.remove(&tab_id);
        self.active_tab_id = Some(tab_id);

        let previous_project_path = self.project_path.clone();
        self.switch_preview_project(Some(path));
        self.preview_tab_menu_path = None;
        self.preview_tab_menu_pos = None;
        (previous_project_path, added)
    }

    pub fn switch_preview_project(&mut self, project: Option<String>) {
        if self.project_path == project {
            return;
        }
        let tabs = std::mem::take(&mut self.preview_tabs);
        let active = self.active_preview_path.take();
        if let Some(previous) = self.project_path.take() {
            self.project_preview_tabs.insert(previous.clone(), tabs);
            self.project_preview_active_path.insert(previous, active);
        } else {
            self.standalone_preview_tabs = tabs;
            if active.is_some() {
                self.standalone_preview_active_path = active;
            }
        }
        if let Some(path) = &project {
            self.preview_tabs = self.project_preview_tabs.remove(path).unwrap_or_default();
            self.active_preview_path = self.project_preview_active_path.remove(path).flatten();
        } else {
            self.preview_tabs = std::mem::take(&mut self.standalone_preview_tabs);
        }
        self.project_path = project;
        self.preview_tab_menu_path = None;
        self.preview_tab_menu_pos = None;
    }
}
