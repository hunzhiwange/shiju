//! Persist navigation targets and explicit aliases. Generated titles stay local.
use super::{App, AppTab, Message, Screen, message};
use desktop_navigation::panel::project_workspace::project_path;
#[cfg(not(target_arch = "wasm32"))]
use desktop_navigation::panel::tabs::EDITOR_TAB_ID;
use desktop_navigation::panel::tabs::{is_closable_main_tab, parse_work_resource_tab_id};
use desktop_ui_controls::settings_navigation::AgentManagementPage;
use gateway_desktop_settings::{OPEN_PROJECT_TABS_PREF_KEY as KEY, OpenTab, SavedTab};
use iced::Task;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub(super) const RENAME_INPUT: &str = "main-tab-rename";

#[derive(Debug, Clone)]
pub enum Rename {
    Start(String),
    Changed(String),
    Save,
    Cancel,
}

pub(super) struct RenameDraft {
    id: String,
    default_title: String,
    pub(super) value: String,
}

#[derive(Default)]
pub(crate) struct State {
    // Wait for this account's first read before writing even an empty layout.
    saved: Option<Vec<(String, Option<String>)>>,
    pub(super) content_changed: bool,
    pub(super) aliases: HashMap<String, String>,
    pub(super) rename: Option<RenameDraft>,
    deferred: HashSet<String>,
}

// Only rebuild known entry points. Never trust a screen, action or title from preferences.
fn page(id: &str) -> Option<(Screen, &'static str)> {
    Some(match id {
        "apps" => (Screen::Apps, "应用"),
        "knowledge" => (Screen::Knowledge, "知识库"),
        crate::apps::workflow::WORKFLOW_TOOL_TAB_ID => (Screen::WorkflowTool, "工作流"),
        "third_party_agents" => (Screen::ThirdPartyAgents, "第三方智能体"),
        "agent_management" => (Screen::AgentManagement(AgentManagementPage::Agents), "智能体"),
        "cron" => (Screen::Cron, "定时任务"),
        "projects" => (Screen::Projects, "项目管理"),
        message::task_board::TAB_ID => (Screen::TaskBoard, "任务池"),
        #[cfg(not(target_arch = "wasm32"))]
        "cli_workbench" => (Screen::CliWorkbench, "我的工作台"),
        #[cfg(not(target_arch = "wasm32"))]
        super::git_workbench::TAB_ID => (Screen::GitWorkbench, "Git 工作台"),
        #[cfg(not(target_arch = "wasm32"))]
        EDITOR_TAB_ID => (Screen::Preview, "文件编辑器"),
        #[cfg(not(target_arch = "wasm32"))]
        super::webview_runtime::download_tab::TAB_ID => (Screen::WebviewDownloads, "下载记录"),
        #[cfg(not(target_arch = "wasm32"))]
        "shiju-digital-employees" => (Screen::DigitalEmployees, "数字员工"),
        #[cfg(not(target_arch = "wasm32"))]
        message::skill_hub::EXPERT_HUB_TAB_ID => {
            (Screen::ExpertHub, message::skill_hub::EXPERT_HUB_TITLE)
        }
        #[cfg(not(target_arch = "wasm32"))]
        message::skill_hub::SHIJU_SKILLS_TAB_ID => {
            (Screen::ShijuSkills, message::skill_hub::SHIJU_SKILLS_TITLE)
        }
        #[cfg(not(target_arch = "wasm32"))]
        message::shiju_apps::SHIJU_APPS_TAB_ID => {
            (Screen::ShijuApps, message::shiju_apps::SHIJU_APPS_TITLE)
        }
        _ => return None,
    })
}

// Project and resource IDs already identify their target. A task board can
// change projects while keeping the same tab ID.
fn identity(tab: &AppTab) -> Option<(&str, Option<&str>)> {
    if tab.screen == Screen::Project {
        #[cfg(not(target_arch = "wasm32"))]
        if parse_work_resource_tab_id(&tab.id).is_some() {
            return Some((&tab.id, None));
        }
        project_path(tab)?;
        return Some((&tab.id, None));
    }
    let (screen, _) = page(&tab.id)?;
    let path = if screen == Screen::TaskBoard { Some(tab.project_path.as_deref()?) } else { None };
    Some((&tab.id, path))
}

fn identities(tabs: &[AppTab]) -> Vec<(String, Option<String>)> {
    tabs.iter()
        .filter_map(identity)
        .map(|(id, path)| (id.to_owned(), path.map(str::to_owned)))
        .collect()
}

fn target(app: &App, tab: &AppTab) -> Option<OpenTab> {
    if let Some(path) = project_path(tab) {
        return Some(OpenTab::Project(path.to_owned()));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(id) = parse_work_resource_tab_id(&tab.id) {
        let resource = super::resource_tabs::promoted_target(app, id)?;
        return Some(OpenTab::Resource { resource, project_path: tab.project_path.clone() });
    }
    let (id, path) = identity(tab)?;
    Some(OpenTab::Page { id: id.into(), project_path: path.map(str::to_owned) })
}

fn snapshot(app: &App) -> Vec<SavedTab> {
    app.navigation_tabs
        .open_tabs
        .iter()
        .filter_map(|tab| {
            let alias = app.main_tabs.aliases.get(&tab.id).map(String::as_str);
            Some(SavedTab::new(target(app, tab)?, alias))
        })
        .collect()
}

impl State {
    pub(super) fn take_deferred(&mut self, id: Option<&str>) -> bool {
        id.is_some_and(|id| self.deferred.remove(id))
    }
}

impl App {
    pub(super) fn rename_main_tab(&mut self, event: Rename) -> Task<Message> {
        match event {
            Rename::Start(id) => {
                self.navigation_panels.close_menu();
                let Some(tab) = self
                    .navigation_tabs
                    .open_tabs
                    .iter()
                    .find(|tab| tab.id == id)
                    .filter(|_| is_closable_main_tab(&id))
                else {
                    return Task::none();
                };
                let default_title = if let Some(resource) = parse_work_resource_tab_id(&id) {
                    super::resource_tabs::title(self, resource)
                } else {
                    let i18n = super::i18n::I18n::new(self.general_settings.desktop_locale);
                    desktop_i18n::other::tab_label(i18n, &id, &tab.title)
                };
                let value = self.main_tabs.aliases.get(&id).unwrap_or(&default_title).clone();
                self.main_tabs.rename = Some(RenameDraft { id, default_title, value });
                return iced::widget::operation::focus(RENAME_INPUT)
                    .chain(iced::widget::operation::select_all(RENAME_INPUT));
            }
            Rename::Changed(value) => {
                if let Some(draft) = &mut self.main_tabs.rename {
                    draft.value = value;
                }
            }
            Rename::Save => {
                let Some(draft) = self.main_tabs.rename.take() else { return Task::none() };
                let name = draft.value.trim();
                if !self.navigation_tabs.open_tabs.iter().any(|tab| tab.id == draft.id)
                    || name.contains(char::is_control)
                {
                    return Task::none();
                }
                let alias =
                    (!name.is_empty() && name != draft.default_title.trim()).then_some(name);
                if self.main_tabs.aliases.get(&draft.id).map(String::as_str) != alias {
                    if let Some(alias) = alias {
                        self.main_tabs.aliases.insert(draft.id, alias.to_owned());
                    } else {
                        self.main_tabs.aliases.remove(&draft.id);
                    }
                    self.main_tabs.content_changed = true;
                }
            }
            Rename::Cancel => self.main_tabs.rename = None,
        }
        Task::none()
    }

    pub(super) fn sync_tab_preferences(&mut self) -> Task<Message> {
        // Moving a resource between the two bars must reach the gateway in one PATCH.
        let mut fields = Map::new();
        #[cfg(not(target_arch = "wasm32"))]
        let activate = super::resource_tabs::sync(self, &mut fields);
        #[cfg(target_arch = "wasm32")]
        let activate = Task::none();
        if self.main_tabs_changed() {
            fields.insert(KEY.into(), json!(snapshot(self)));
        }
        if fields.is_empty() {
            return activate;
        }
        Task::batch([activate, self.save_desktop_preferences(fields)])
    }

    fn main_tabs_changed(&mut self) -> bool {
        let nav = &self.navigation_tabs;
        let open = |id: &str| nav.open_tabs.iter().any(|tab| tab.id == id);
        if self.main_tabs.rename.as_ref().is_some_and(|draft| !open(&draft.id)) {
            self.main_tabs.rename = None;
        }
        self.main_tabs.aliases.retain(|id, _| open(id));
        // Opening a page via a menu already ran its normal initialization.
        self.main_tabs.take_deferred(nav.active_tab_id.as_deref());
        let Some(saved) = &mut self.main_tabs.saved else { return false };
        // Avoid cloning paths or serializing JSON for unrelated updates.
        let current = nav.open_tabs.iter().filter_map(identity);
        if !self.main_tabs.content_changed
            && current.eq(saved.iter().map(|(id, path)| (id.as_str(), path.as_deref())))
        {
            return false;
        }
        self.main_tabs.deferred.retain(|id| nav.open_tabs.iter().any(|tab| &tab.id == id));
        self.main_tabs.content_changed = false;
        *saved = identities(&nav.open_tabs);
        true
    }

    pub(super) fn restore_main_tabs(&mut self, cfg: &Value) {
        // A second bootstrap response must never reopen a tab the user has closed.
        if self.main_tabs.saved.is_some() {
            return;
        }
        let existing = self.navigation_tabs.open_tabs.len();
        let i18n = super::i18n::I18n::new(self.general_settings.desktop_locale);
        let entries = cfg.get(KEY).and_then(Value::as_array).into_iter().flatten();
        for saved in entries.filter_map(SavedTab::from_preference) {
            let (entry, alias) = match saved {
                SavedTab::Plain(tab) => (tab, None),
                SavedTab::Renamed { tab, alias } => (tab, Some(alias)),
            };
            // A menu or startup action may have opened this target before preferences arrived.
            if let Some(tab) =
                self.navigation_tabs.open_tabs[..existing].iter().find(|tab| match &entry {
                    OpenTab::Project(path) => project_path(tab) == Some(path.as_str()),
                    OpenTab::Page { id, .. } => tab.id == *id,
                    OpenTab::Resource { .. } => false,
                })
            {
                if let Some(alias) = alias
                    && is_closable_main_tab(&tab.id)
                {
                    self.main_tabs.aliases.entry(tab.id.clone()).or_insert(alias);
                }
                continue;
            }
            let index = self.navigation_tabs.open_tabs.len();
            match entry {
                OpenTab::Project(path) => self.navigation_tabs.restore_project_tab(&path),
                #[cfg(not(target_arch = "wasm32"))]
                OpenTab::Resource { resource, project_path } => {
                    super::resource_tabs::restore_promoted(self, project_path, resource);
                }
                #[cfg(target_arch = "wasm32")]
                OpenTab::Resource { .. } => continue,
                OpenTab::Page { id, project_path } => {
                    let Some((screen, label)) = page(&id) else { continue };
                    if self.navigation_tabs.open_tabs.iter().any(|tab| tab.id == id) {
                        continue;
                    }
                    self.main_tabs.deferred.insert(id.clone());
                    self.navigation_tabs.open_tabs.push(AppTab {
                        id,
                        title: i18n.__(label).into(),
                        screen,
                        project_path,
                    });
                }
            }
            // Promoted resources receive a fresh runtime ID. A duplicate may add no tab.
            if let Some(alias) = alias
                && let Some(tab) = self.navigation_tabs.open_tabs.get(index)
            {
                self.main_tabs.aliases.insert(tab.id.clone(), alias);
            }
        }
        // Keep tabs opened during the GET. The next sync includes them in the merged layout.
        self.main_tabs.saved = Some(identities(&self.navigation_tabs.open_tabs[existing..]));
    }

    pub(super) fn clear_main_tabs(&mut self) -> bool {
        let nav = &mut self.navigation_tabs;
        let mut removed_active = false;
        nav.open_tabs.retain(|tab| {
            if project_path(tab).is_none() && page(&tab.id).is_none() {
                return true;
            }
            removed_active |= nav.active_tab_id.as_ref() == Some(&tab.id);
            false
        });
        nav.deferred_project_tabs.clear();
        nav.hovered_tab_id = None;
        self.main_tabs = State::default();
        removed_active
    }
}

#[cfg(test)]
#[path = "main_tabs_tests.rs"]
mod tests;
