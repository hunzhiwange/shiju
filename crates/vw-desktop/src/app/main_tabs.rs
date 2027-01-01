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

#[cfg(not(target_arch = "wasm32"))]
pub(super) mod layout;
#[cfg(not(target_arch = "wasm32"))]
use gateway_desktop_settings::OPEN_TAB_LAYOUT_PREF_KEY as LAYOUT;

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
    saved: Option<Vec<(String, Option<String>)>>,
    saved_selection: Option<String>,
    saved_session: Option<String>,
    pending_selection: Option<String>,
    pub(super) has_layout: bool,
    pub(super) content_changed: bool,
    pub(super) aliases: HashMap<String, String>,
    pub(super) rename: Option<RenameDraft>,
    pub(super) home_search: Option<super::resource_tabs::HomeSearch>,
    pub(super) pane_menu: Option<(String, super::resource_tabs::PaneMenu)>,
    pub(super) active_chat: Option<u64>,
    pub(super) parked_chats: HashMap<String, super::resource_tabs::chat::Pane>,
    pub(super) empty_chat_editor: iced::widget::text_editor::Content,
    pub(super) editor_selection: Option<String>,
    pub(super) cron_selection: Option<super::state::CronSettingsTab>,
    deferred: HashSet<String>,
}

fn page(id: &str) -> Option<(Screen, &'static str)> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(tab) = super::git_workbench::Tab::from_id(id) {
        return Some((Screen::GitWorkbench, tab.title()));
    }
    Some(match id {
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
        EDITOR_TAB_ID => (Screen::Preview, "文件编辑器"),
        #[cfg(not(target_arch = "wasm32"))]
        "webview-bookmarks" => (Screen::WebviewBookmarks, "收藏夹"),
        #[cfg(not(target_arch = "wasm32"))]
        "webview-passwords" => (Screen::WebviewPasswords, "密码和自动填充"),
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

pub(super) fn target(app: &App, tab: &AppTab) -> Option<OpenTab> {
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

fn saved_tabs(app: &App) -> (Vec<&str>, Vec<SavedTab>) {
    app.navigation_tabs
        .open_tabs
        .iter()
        .filter_map(|tab| {
            let alias = app.main_tabs.aliases.get(&tab.id).map(String::as_str);
            Some((tab.id.as_str(), SavedTab::new(target(app, tab)?, alias)))
        })
        .unzip()
}

#[cfg(test)]
fn snapshot(app: &App) -> Vec<SavedTab> {
    saved_tabs(app).1
}

fn tab_preferences(app: &App) -> Map<String, Value> {
    let mut fields = Map::new();
    let (_slots, tabs) = saved_tabs(app);
    fields.insert(KEY.into(), json!(tabs));
    #[cfg(not(target_arch = "wasm32"))]
    fields.insert(
        LAYOUT.into(),
        json!(layout::Layout::capture(
            app,
            &app.navigation_tabs,
            &app.main_tabs,
            app.session_state.active_session_id.as_deref(),
            &app.session_state.parked_project_tab_sessions,
            &_slots,
        )),
    );
    fields
}

impl State {
    pub(crate) fn for_secondary() -> Self {
        Self { saved: Some(Vec::new()), ..Self::default() }
    }

    pub(super) fn take_deferred(&mut self, id: Option<&str>) -> bool {
        id.is_some_and(|id| self.deferred.remove(id))
    }
}

impl App {
    pub(super) fn rename_main_tab(&mut self, event: Rename) -> Task<Message> {
        match event {
            Rename::Start(id) => {
                self.navigation_panels.close_menu();
                let default_title = if let Some(resource) = parse_work_resource_tab_id(&id) {
                    if !self.resource_tabs.contains_tab(&id) {
                        return Task::none();
                    }
                    super::resource_tabs::title(self, resource)
                } else {
                    let Some(tab) = self
                        .navigation_tabs
                        .open_tabs
                        .iter()
                        .find(|tab| tab.id == id && is_closable_main_tab(&id))
                    else {
                        return Task::none();
                    };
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
                if name.contains(char::is_control)
                    || !(self.navigation_tabs.open_tabs.iter().any(|tab| tab.id == draft.id)
                        || self.resource_tabs.contains_tab(&draft.id))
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

    pub(super) fn activate_restored_tab(&mut self) -> Task<Message> {
        let Some(id) = self.main_tabs.pending_selection.take() else { return Task::none() };
        if self.navigation_tabs.screen != Screen::Home || self.session_state.active_session_id.is_some()
        {
            return Task::none();
        }
        let Some(tab) = self.navigation_tabs.open_tabs.iter().find(|tab| tab.id == id) else {
            return Task::none();
        };
        if !tab.screen.visible() {
            return Task::none();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = project_path(tab)
            && super::config::gateway_client_endpoint().is_loopback()
            && !std::path::Path::new(path).is_dir()
        {
            return Task::none();
        }
        message::view::panel::tabs::update(self, message::ViewMessage::TabSelected(id))
    }

    pub(super) fn sync_tab_preferences(&mut self) -> Task<Message> {
        let select = self.activate_restored_tab();
        if self.navigation_tabs.screen != Screen::Home
            || self.navigation_panels.show_system_settings
        {
            self.main_tabs.home_search = None;
        }
        let mut fields = Map::new();
        #[cfg(not(target_arch = "wasm32"))]
        let activate = super::resource_tabs::sync(self, &mut fields);
        #[cfg(target_arch = "wasm32")]
        let activate = Task::none();
        if self.main_tabs_changed() && self.main_windows.len() <= 1 {
            fields.extend(tab_preferences(self));
        }
        if fields.is_empty() {
            return Task::batch([select, activate]);
        }
        Task::batch([select, activate, self.save_desktop_preferences(fields)])
    }

    fn main_tabs_changed(&mut self) -> bool {
        self.navigation_tabs.reconcile_groups();
        let nav = &self.navigation_tabs;
        if self.main_tabs.pane_menu.as_ref().is_some_and(|(id, _)| {
            self.navigation_panels.tab_context_menu.is_some()
                || !super::resource_tabs::pane_menu_target(self, id)
        }) {
            self.main_tabs.pane_menu = None;
        }
        let open = |id: &str| nav.open_tabs.iter().any(|tab| tab.id == id);
        let resources = &self.resource_tabs;
        let live = |id: &str| open(id) || resources.contains_tab(id);
        if self.main_tabs.rename.as_ref().is_some_and(|draft| !live(&draft.id)) {
            self.main_tabs.rename = None;
        }
        self.main_tabs.aliases.retain(|id, _| live(id));
        self.main_tabs.take_deferred(nav.active_tab_id.as_deref());
        let Some(saved) = &mut self.main_tabs.saved else { return false };
        let current = nav.open_tabs.iter().filter_map(identity);
        if !self.main_tabs.content_changed
            && self.main_tabs.saved_selection == nav.active_tab_id
            && self.main_tabs.saved_session == self.session_state.active_session_id
            && current.eq(saved.iter().map(|(id, path)| (id.as_str(), path.as_deref())))
        {
            return false;
        }
        self.main_tabs.deferred.retain(|id| nav.open_tabs.iter().any(|tab| &tab.id == id));
        self.main_tabs.content_changed = false;
        self.main_tabs.saved_selection = nav.active_tab_id.clone();
        self.main_tabs.saved_session = self.session_state.active_session_id.clone();
        *saved = identities(&nav.open_tabs);
        true
    }

    pub(super) fn restore_main_tabs(&mut self, cfg: &Value) {
        if self.main_tabs.saved.is_some() {
            return;
        }
        let existing = self.navigation_tabs.open_tabs.len();
        let i18n = super::i18n::I18n::new(self.general_settings.desktop_locale);
        let entries = cfg.get(KEY).and_then(Value::as_array).into_iter().flatten();
        let mut slots = Vec::new();
        for (slot, raw) in entries.enumerate() {
            slots.push(None);
            let Some(saved) = SavedTab::from_preference(raw) else { continue };
            let (entry, alias) = match saved {
                SavedTab::Plain(tab) => (tab, None),
                SavedTab::Renamed { tab, alias } => (tab, Some(alias)),
            };
            if let Some(tab) =
                self.navigation_tabs.open_tabs[..existing].iter().find(|tab| match &entry {
                    OpenTab::Project(path) => project_path(tab) == Some(path.as_str()),
                    OpenTab::Page { id, .. } => tab.id == *id,
                    OpenTab::Resource { .. } => false,
                })
            {
                if matches!(entry, OpenTab::Page { .. })
                    && is_closable_main_tab(&tab.id)
                    && tab.screen.visible()
                    && self.navigation_tabs.tab_group(&tab.id).is_none()
                {
                    slots[slot] = Some(tab.id.clone());
                }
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
            if let Some(tab) = self.navigation_tabs.open_tabs.get(index) {
                if tab.screen.visible() {
                    slots[slot] = Some(tab.id.clone());
                }
                if let Some(alias) = alias {
                    self.main_tabs.aliases.insert(tab.id.clone(), alias);
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(layout) = cfg.get(LAYOUT)
            .and_then(|value| serde_json::from_value::<layout::Layout>(value.clone()).ok())
        {
            layout.restore(self, &slots);
            if existing > 1 || self.navigation_tabs.screen != Screen::Home {
                self.main_tabs.pending_selection = None;
            }
        }
        self.main_tabs.saved_selection = self.navigation_tabs.active_tab_id.clone();
        self.main_tabs.saved_session = self.session_state.active_session_id.clone();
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
        nav.tab_groups.clear();
        nav.hovered_tab_id = None;
        self.main_tabs = State::default();
        removed_active
    }
}

#[cfg(test)]
#[path = "main_tabs_tests.rs"]
mod tests;
