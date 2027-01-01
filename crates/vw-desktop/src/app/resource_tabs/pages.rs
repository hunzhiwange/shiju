use super::{App, Event, Kind, Message, Screen, apps::Page, find_mut, mark_changed, message};
use crate::app::digital_employees::{self, Page as Employee};
use crate::app::message::{self as messages, SkillHubMessage, ViewMessage};
use crate::app::skill_hub::{ExpertHubSection as Hub, PublicSkillTab as Public, SkillTab};
use crate::app::state::CronSettingsTab as Cron;
use crate::app::views::workflow_manager::{
    self, WorkflowManagerMessage, WorkflowManagerTab as Workflow,
};
use crate::app::{components, views};
use desktop_app_launch::ShijuAppsTab as AppTab;
use desktop_assets::assets::Icon;
use desktop_expert_hub::views::workspace::Screen as Catalog;
use desktop_ui_controls::settings_navigation::AgentManagementPage as Agent;
use desktop_ui_controls::settings_navigation::ThirdPartyPage;
use gateway_desktop_settings::ResourcePage as Key;
use iced::{Element, Task};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Agent(Agent),
    Cron(Cron),
    Hub(Hub),
    Skills(Public),
    ShijuSkills(SkillTab),
    ShijuApps(AppTab),
    Employee(Employee),
    WorkflowManager(Workflow),
    ThirdPartySessions,
    Downloads,
}

#[derive(PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) key: Key,
    section: Section,
    pub(super) title: &'static str,
    pub(super) icon: Icon,
}

const fn entry(key: Key, section: Section, title: &'static str, icon: Icon) -> Entry {
    Entry { key, section, title, icon }
}

const fn agent(key: Key, page: Agent, icon: Icon) -> Entry {
    entry(key, Section::Agent(page), page.label(), icon)
}

static PAGES: &[Entry] = &[
    agent(Key::Agents, Agent::Agents, Icon::Robot),
    agent(Key::Acp, Agent::Acp, Icon::Terminal),
    agent(Key::Mcp, Agent::Mcp, Icon::HddNetwork),
    agent(Key::Plugins, Agent::Plugins, Icon::Box),
    agent(Key::Channels, Agent::Channels, Icon::ChatTextFill),
    entry(Key::Cron, Section::Cron(Cron::Jobs), "定时任务", Icon::Clock),
    entry(Key::CronHistory, Section::Cron(Cron::History), "运行记录", Icon::ListUl),
    entry(Key::CronConfig, Section::Cron(Cron::Config), "定时任务配置", Icon::Gear),
    entry(Key::Scheduler, Section::Cron(Cron::Scheduler), "调度器", Icon::Sliders),
    entry(Key::EmployeeSchedules, Section::Cron(Cron::Employee), "员工排程", Icon::Calendar),
    entry(Key::Experts, Section::Hub(Hub::Experts), "专家", Icon::PersonCircle),
    entry(Key::Connectors, Section::Hub(Hub::Connectors), "连接器", Icon::Link),
    entry(Key::Skills, Section::Skills(Public::Recommended), "技能", Icon::Wrench),
    entry(Key::ShijuKnowledge, Section::Hub(Hub::Knowledge), "识矩知识库", Icon::Journals),
    entry(Key::ShijuSkills, Section::ShijuSkills(SkillTab::Marketplace), "识矩技能", Icon::Box),
    entry(Key::ShijuApps, Section::ShijuApps(AppTab::Mine), "识矩应用", Icon::Grid1x2),
    entry(Key::SkillHub, Section::Skills(Public::SkillHub), "SkillHub", Icon::Globe),
    entry(Key::SkillBundles, Section::Skills(Public::Suites), "技能套件", Icon::Box),
    entry(Key::LocalSkills, Section::Skills(Public::LocalSkills), "本地技能", Icon::FolderClosed),
    entry(
        Key::InstalledSkills,
        Section::ShijuSkills(SkillTab::Installed),
        "我安装的技能",
        Icon::Download,
    ),
    entry(
        Key::CreatedSkills,
        Section::ShijuSkills(SkillTab::Mine),
        "我创建的技能",
        Icon::PencilSquare,
    ),
    entry(Key::FavoriteApps, Section::ShijuApps(AppTab::Favorites), "我收藏的应用", Icon::Star),
    entry(Key::AppStore, Section::ShijuApps(AppTab::Store), "应用商店", Icon::Grid1x2),
    entry(Key::CreatedApps, Section::ShijuApps(AppTab::Created), "我创建的应用", Icon::Braces),
    entry(Key::DigitalEmployees, Section::Employee(Employee::Workbench), "数字员工", Icon::Home),
    entry(Key::EmployeeBoard, Section::Employee(Employee::Board), "任务看板", Icon::Grid1x2),
    entry(Key::EmployeeTasks, Section::Employee(Employee::Tasks), "任务中心", Icon::ClipboardCheck),
    entry(
        Key::PrivateEmployees,
        Section::Employee(Employee::Assistants),
        "私有员工",
        Icon::PersonCircle,
    ),
    entry(Key::SharedEmployees, Section::Employee(Employee::Shared), "共享员工", Icon::Person),
    entry(
        Key::EmployeeWorkflows,
        Section::Employee(Employee::Workflows),
        "工作流程",
        Icon::GitBranch,
    ),
    entry(
        Key::WorkflowManager,
        Section::WorkflowManager(Workflow::LifecycleDefinition),
        "任务编排",
        Icon::Bezier,
    ),
    entry(
        Key::StatusCatalog,
        Section::WorkflowManager(Workflow::StatusCatalog),
        "状态库",
        Icon::ListUl,
    ),
    entry(Key::ThirdPartySessions, Section::ThirdPartySessions, "第三方会话", Icon::ChatTextFill),
    entry(Key::Downloads, Section::Downloads, "下载记录", Icon::Download),
];

pub(super) fn actions(id: u64) -> impl Iterator<Item = (Icon, &'static str, Event)> {
    PAGES
        .iter()
        .filter(|page| page.visible())
        .map(move |page| (page.icon, page.title, Event::OpenPage(id, page.key)))
}

pub(super) fn featured(action: &Event) -> bool {
    matches!(
        action,
        Event::OpenPage(
            _,
            Key::Agents
                | Key::Cron
                | Key::Experts
                | Key::Connectors
                | Key::Skills
                | Key::ShijuKnowledge
                | Key::ShijuSkills
                | Key::ShijuApps
        )
    )
}

// Preferences and system settings can arrive in either order during startup.
pub(super) fn saved(key: Key) -> Option<&'static Entry> {
    PAGES.iter().find(|page| page.key == key)
}

pub(super) fn lookup(key: Key) -> Option<&'static Entry> {
    saved(key).filter(|page| page.visible())
}

impl Entry {
    pub(super) fn visible(&self) -> bool {
        match self.section {
            Section::Hub(Hub::Connectors | Hub::Knowledge) | Section::Cron(Cron::Employee) => {
                desktop_ui_controls::shiju_cloud_enabled()
            }
            _ => self.screen().visible(),
        }
    }

    pub(super) fn screen(&self) -> Screen {
        match self.section {
            Section::Agent(page) => Screen::AgentManagement(page),
            Section::Cron(_) => Screen::Cron,
            Section::Hub(_) | Section::Skills(_) => Screen::ExpertHub,
            Section::ShijuSkills(_) => Screen::ShijuSkills,
            Section::ShijuApps(_) => Screen::ShijuApps,
            Section::Employee(_) => Screen::DigitalEmployees,
            Section::WorkflowManager(_) => Screen::WorkflowManager,
            Section::ThirdPartySessions => Screen::ThirdPartyAgents,
            Section::Downloads => Screen::WebviewDownloads,
        }
    }

    pub(super) fn view<'a>(&self, app: &'a App, id: u64) -> Element<'a, Message> {
        if !self.visible() {
            let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
            return iced::widget::center(iced::widget::text(i18n.__("识矩云服务未启用"))).into();
        }
        let content = match self.section {
            Section::Agent(page) => components::system_settings_agents::management_view(app, page),
            Section::Cron(tab) => return components::system_settings_cron::page_at(app, tab),
            Section::Hub(section) => views::expert_hub::standalone(app, Catalog::Section(section)),
            Section::Skills(tab) => views::expert_hub::standalone(app, Catalog::Public(tab)),
            Section::ShijuSkills(tab) => views::expert_hub::standalone(app, Catalog::Skills(tab)),
            Section::ShijuApps(tab) => views::expert_hub::standalone(app, Catalog::Apps(tab)),
            Section::Employee(page) => return digital_employees::standalone(app, page),
            Section::WorkflowManager(tab) => return views::workflow_manager::view_at(app, tab),
            Section::ThirdPartySessions => {
                return components::third_party_settings::view_at(app, ThirdPartyPage::Sessions);
            }
            Section::Downloads => return app.view_tab_page(self.screen(), None),
        };
        let source = self.section;
        content.map(move |event| navigation(id, source, event))
    }

    pub(super) fn activate(&self, app: &mut App) -> Task<Message> {
        if !self.visible() {
            return Task::none();
        }
        match self.section {
            Section::Agent(page) => messages::settings::refresh_agent_management(app, page),
            Section::Cron(tab) => {
                app.cron_settings.active_tab = tab;
                messages::settings::refresh_cron_page(app)
            }
            Section::Hub(section) => messages::skill_hub::activate_section(app, section),
            Section::Skills(tab) => messages::skill_hub::activate_public(app, tab),
            Section::ShijuSkills(tab) => {
                if app.expert_hub.skill_tab != tab {
                    app.expert_hub.detail = None;
                }
                messages::skill_hub::update(app, SkillHubMessage::SelectSkillTab(tab))
            }
            Section::ShijuApps(tab) => {
                messages::shiju_apps::update(app, messages::ShijuAppsMessage::SelectTab(tab))
            }
            Section::Employee(page) => digital_employees::activate_page(app, page),
            Section::WorkflowManager(tab) => Task::batch([
                workflow_manager::update_app(app, WorkflowManagerMessage::SelectTab(tab)),
                workflow_manager::update_app(app, WorkflowManagerMessage::RefreshLifecycles),
            ]),
            Section::ThirdPartySessions => {
                components::third_party_settings::navigate(app, ThirdPartyPage::Sessions)
            }
            Section::Downloads => {
                use crate::app::webview_runtime::download_tab;
                download_tab::update(app, download_tab::Event::Refresh)
            }
        }
    }

    // These pages can navigate indirectly too, e.g. opening a job's run history.
    pub(super) fn sync_selection(&self, app: &mut App, id: u64) {
        let section = match self.section {
            Section::ThirdPartySessions
                if app.apps_catalog.third_party_page == ThirdPartyPage::Agents =>
            {
                set_app(app, id, Page::Agents);
                return;
            }
            Section::Cron(_) => Section::Cron(app.cron_settings.active_tab),
            Section::Employee(_) => Section::Employee(app.digital_employees.page),
            Section::Skills(_) => Section::Skills(app.expert_hub.public_market.tab),
            Section::ShijuSkills(_) => Section::ShijuSkills(app.expert_hub.skill_tab),
            Section::ShijuApps(_) => Section::ShijuApps(app.shiju_apps.tab),
            Section::WorkflowManager(_) => {
                Section::WorkflowManager(app.workflow_manager.active_tab())
            }
            _ => return,
        };
        if section != self.section
            && let Some(next) = PAGES.iter().find(|page| page.section == section && page.visible())
        {
            set_app(app, id, Page::Standalone(next));
        }
    }
}

fn navigation(id: u64, source: Section, event: Message) -> Message {
    let target = match (source, &event) {
        (Section::Agent(_), Message::View(view)) => match view.as_ref() {
            ViewMessage::OpenAgentManagement(Some(page)) => Section::Agent(*page),
            _ => return event,
        },
        (Section::Agent(_), _) => return event,
        (_, Message::SkillHub(hub)) => match hub.as_ref() {
            SkillHubMessage::SelectSection(Hub::Skills) => Section::Skills(Public::Recommended),
            SkillHubMessage::SelectSection(section) => Section::Hub(*section),
            SkillHubMessage::OpenShijuSkills => Section::ShijuSkills(SkillTab::Marketplace),
            _ => return event,
        },
        (_, Message::ShijuApps(apps))
            if matches!(apps.as_ref(), messages::ShijuAppsMessage::Open) =>
        {
            Section::ShijuApps(AppTab::Mine)
        }
        _ => return event,
    };
    PAGES
        .iter()
        .find(|page| page.section == target && page.visible())
        .map_or(Message::None, |page| message(Event::SwitchPage(id, page.key)))
}

fn set_app(app: &mut App, id: u64, page: Page) {
    if let Some(tab) = find_mut(app, id) {
        tab.kind = Kind::App(page);
        app.resource_tabs.active_app = Some((id, page));
        mark_changed(app, id);
    }
}

pub(super) fn sync_agents(app: &mut App, id: u64) {
    if app.apps_catalog.third_party_page == ThirdPartyPage::Sessions
        && let Some(entry) = lookup(Key::ThirdPartySessions)
    {
        set_app(app, id, Page::Standalone(entry));
    }
}

pub(super) fn switch(app: &mut App, id: u64, key: Key) -> Task<Message> {
    let Some(next) = lookup(key) else { return Task::none() };
    let Some(Kind::App(Page::Standalone(current))) = super::find(app, id).map(|tab| &tab.kind)
    else {
        return Task::none();
    };
    let catalog = |section| {
        matches!(
            section,
            Section::Hub(_) | Section::Skills(_) | Section::ShijuSkills(_) | Section::ShijuApps(_)
        )
    };
    let same_group = match current.section {
        Section::Agent(_) => matches!(next.section, Section::Agent(_)),
        section => catalog(section) && catalog(next.section),
    };
    if !same_group || current.key == key || !current.visible() {
        return Task::none();
    }
    set_app(app, id, Page::Standalone(next));
    next.activate(app)
}

#[cfg(test)]
#[path = "pages_tests.rs"]
mod tests;
