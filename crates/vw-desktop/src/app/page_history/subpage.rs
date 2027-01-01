use crate::app::message::{
    PreviewMessage, SettingsMessage, ViewMessage, knowledge_tool, preview, project, settings, view,
};
use crate::app::{App, Message, Screen};
use desktop_expert_hub::state::KnowledgeDetailTab;
use desktop_settings_channels::{messages::ChannelsMessage, state::ChannelsSettingsTab};
use desktop_settings_cron::{message::ListMessage, state::CronSettingsTab};
use desktop_settings_mcp::{settings_message::McpMessage, state::McpSettingsTab};
use desktop_settings_providers::state::ModelConfigTab;
use desktop_settings_shell::{SystemTab, search::SystemSettingsSearchTarget as SettingsTarget};
use desktop_ui_controls::settings_navigation::AgentManagementPage;
use desktop_workflow_ui::workflow_manager::{WorkflowManagerMessage, WorkflowManagerTab};
use iced::Task;

#[cfg(not(target_arch = "wasm32"))]
mod catalog;
mod third_party;

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Subpage {
    Main,
    Chat(ChatPage),
    Knowledge(Option<Dataset>),
    Automation(CronSettingsTab, Option<String>),
    Workflow(WorkflowManagerTab, Option<String>),
    Models(Option<(String, String)>),
    Channels(ChannelsSettingsTab),
    Mcp(McpSettingsTab),
    Preview(Option<String>),
    Usage(Option<desktop_usage::center::state::DetailTab>),
    ThirdParty(Box<third_party::Page>),
    #[cfg(not(target_arch = "wasm32"))]
    Catalog(catalog::Page),
    #[cfg(not(target_arch = "wasm32"))]
    Employees(crate::app::digital_employees::history::HistoryPage),
    #[cfg(not(target_arch = "wasm32"))]
    Git(crate::app::git_workbench::history::HistoryPage),
    #[cfg(not(target_arch = "wasm32"))]
    Terminal(crate::app::cli_workbench::history::HistoryPage),
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct ChatPage {
    project: String,
    session: Option<String>,
    gateway_user_generation: u64,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Dataset {
    id: String,
    tab: KnowledgeDetailTab,
    document: Option<String>,
}

impl Subpage {
    pub(super) fn settings(app: &App, target: SettingsTarget) -> Self {
        match target {
            SettingsTarget::TopLevel(SystemTab::TaskWorkflow) => {
                Self::current(app, Screen::WorkflowManager)
            }
            SettingsTarget::Models(ModelConfigTab::Models) => Self::Models(
                app.model_settings
                    .detail_modal
                    .as_ref()
                    .map(|detail| (detail.provider_id.clone(), detail.model_id.clone())),
            ),
            _ => Self::Main,
        }
    }

    pub(super) fn current(app: &App, screen: Screen) -> Self {
        match screen {
            Screen::Project
                if view::panel::tabs::active_work_resource_tab(app).is_some() => Self::Main,
            Screen::Project => {
                app.navigation_tabs.project_path.as_ref().map_or(Self::Main, |project| {
                    Self::Chat(ChatPage {
                        project: project.clone(),
                        session: app.session_state.active_session_id.clone(),
                        gateway_user_generation: app.session_state.gateway_user_generation,
                    })
                })
            }
            Screen::Knowledge => {
                let state = &app.knowledge;
                Self::Knowledge(
                    state.selected_dataset_id.as_ref().filter(|_| !state.showing_dataset_list).map(
                        |id| Dataset {
                            id: id.clone(),
                            tab: state.active_tab,
                            document: state
                                .selected_document_id
                                .clone()
                                .filter(|_| state.document_preview_open),
                        },
                    ),
                )
            }
            Screen::Cron => {
                let state = &app.cron_settings;
                Self::Automation(
                    state.active_tab,
                    state.open_job_id.clone().filter(|_| state.active_tab == CronSettingsTab::Jobs),
                )
            }
            Screen::WorkflowManager => {
                let tab = app.workflow_manager.active_tab();
                let id = (tab == WorkflowManagerTab::LifecycleDefinition)
                    .then(|| app.workflow_manager.selected_workflow_id())
                    .flatten()
                    .map(str::to_owned);
                Self::Workflow(tab, id)
            }
            Screen::Preview => Self::Preview(app.navigation_tabs.active_preview_path.clone()),
            Screen::AgentManagement(AgentManagementPage::Channels) => {
                Self::Channels(app.channels_settings.active_tab)
            }
            Screen::AgentManagement(AgentManagementPage::Mcp) => {
                Self::Mcp(app.mcp_settings.active_tab)
            }
            Screen::Usage => Self::Usage(app.usage_center.open.then_some(app.usage_center.tab)),
            Screen::ThirdPartyAgents => Self::ThirdParty(Box::new(third_party::Page::current(app))),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::ExpertHub | Screen::ShijuSkills | Screen::ShijuApps => {
                Self::Catalog(catalog::Page::current(app, screen))
            }
            #[cfg(not(target_arch = "wasm32"))]
            Screen::DigitalEmployees => {
                Self::Employees(crate::app::digital_employees::history::HistoryPage::current(app))
            }
            #[cfg(not(target_arch = "wasm32"))]
            Screen::GitWorkbench => {
                Self::Git(crate::app::git_workbench::history::HistoryPage::current(app))
            }
            #[cfg(not(target_arch = "wasm32"))]
            Screen::CliWorkbench => {
                use crate::app::cli_workbench::{Surface, history::HistoryPage};
                Self::Terminal(HistoryPage::current(app, Surface::Workbench))
            }
            _ => Self::Main,
        }
    }

    pub(super) fn available(&self, app: &App) -> bool {
        match self {
            Self::Chat(page) => page.available(app),
            Self::Knowledge(Some(dataset)) => {
                let state = &app.knowledge;
                state.datasets.iter().any(|item| item.id.as_str() == dataset.id.as_str())
                    && dataset.document.as_ref().is_none_or(|id| {
                        state.selected_dataset_id.as_ref() != Some(&dataset.id)
                            || state.loading_documents
                            || state
                                .documents
                                .iter()
                                .any(|document| document.id.as_str() == id.as_str())
                    })
            }
            Self::Automation(_, Some(id)) => app.cron_settings.jobs.iter().any(|job| job.id == *id),
            Self::Workflow(_, Some(id)) => app.workflow_manager.workflow_ids().contains(id),
            Self::Models(Some((provider, model))) => {
                app.model_settings.providers.iter().any(|item| {
                    item.id == *provider && item.models.iter().any(|item| item.id == *model)
                })
            }
            Self::Preview(path) => {
                let tabs = &app.navigation_tabs;
                let files = if tabs.project_path.is_none() {
                    &tabs.preview_tabs
                } else {
                    &tabs.standalone_preview_tabs
                };
                path.as_ref().map_or_else(
                    || files.is_empty(),
                    |path| files.iter().any(|file| file.path == *path),
                )
            }
            Self::ThirdParty(page) => page.available(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Catalog(page) => page.available(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Employees(page) => page.available(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Git(page) => page.available(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Terminal(page) => page.available(app),
            _ => true,
        }
    }

    pub(super) fn restore(&self, app: &mut App) -> Task<Message> {
        match self {
            Self::Chat(page) => {
                let panel = if crate::app::resource_tabs::board::active_id(app).is_some() {
                    let mode = app.navigation_mode.workspace_mode;
                    let previous = crate::app::resource_tabs::last_fixed_mode(app, mode);
                    view::panel::work_workspace::update(app, ViewMessage::WorkResourceModeSelected(previous))
                } else {
                    Task::none()
                };
                Task::batch([panel, page.restore(app)])
            }
            Self::Knowledge(dataset) => restore_knowledge(app, dataset.as_ref()),
            Self::Automation(tab, job) => {
                let select = if app.cron_settings.active_tab == *tab {
                    Task::none()
                } else {
                    settings::update(app, SettingsMessage::CronTabSelected(*tab))
                };
                let detail = if app.cron_settings.open_job_id == *job {
                    Task::none()
                } else {
                    settings::update(
                        app,
                        SettingsMessage::CronList(match job {
                            Some(id) => ListMessage::OpenTask(id.clone()),
                            None => ListMessage::CloseTask,
                        }),
                    )
                };
                Task::batch([select, detail])
            }
            Self::Workflow(tab, id) => {
                use crate::app::views::workflow_manager::update_app as update;
                let select = update(app, WorkflowManagerMessage::SelectTab(*tab));
                let workflow = id.as_ref().map_or_else(Task::none, |id| {
                    update(app, WorkflowManagerMessage::SelectWorkflow(id.clone()))
                });
                Task::batch([select, workflow])
            }
            Self::Models(detail) => settings::update(
                app,
                match detail {
                    Some((provider, model)) => {
                        SettingsMessage::ModelDetailOpen(provider.clone(), model.clone())
                    }
                    None => SettingsMessage::ModelDetailClose,
                },
            ),
            Self::Channels(tab) => {
                settings::update(app, SettingsMessage::Channels(ChannelsMessage::TabSelected(*tab)))
            }
            Self::Mcp(tab) => {
                settings::update(app, SettingsMessage::Mcp(McpMessage::TabSelected(*tab)))
            }
            Self::Preview(Some(path)) => preview::update(app, PreviewMessage::Select(path.clone())),
            Self::Usage(tab) => restore_usage(app, *tab),
            Self::ThirdParty(page) => page.restore(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Catalog(page) => page.restore(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Employees(page) => page.restore(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Git(page) => page.restore(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Terminal(page) => page.restore(app),
            _ => Task::none(),
        }
    }

    pub(super) fn loading_from(&self, current: &Self, app: &App) -> Option<bool> {
        match (self, current) {
            (Self::Knowledge(Some(target)), Self::Knowledge(Some(current)))
                if target.id == current.id
                    && target.tab == current.tab
                    && target.document.is_some()
                    && current.document.is_none() =>
            {
                Some(app.knowledge.loading_documents)
            }
            (Self::ThirdParty(target), Self::ThirdParty(current)) => {
                target.loading_from(current, app)
            }
            #[cfg(not(target_arch = "wasm32"))]
            (Self::Catalog(target), Self::Catalog(current)) => target.loading_from(current, app),
            #[cfg(not(target_arch = "wasm32"))]
            (Self::Git(target), Self::Git(current)) => target.loading_from(current, app),
            _ => None,
        }
    }
}

impl ChatPage {
    fn info<'a>(&self, app: &'a App, id: &str) -> Option<&'a session_info::Info> {
        let active = (app.navigation_tabs.project_path.as_ref() == Some(&self.project))
            .then_some(app.session_state.sessions.as_slice())
            .unwrap_or_default();
        active
            .iter()
            .chain(app.workspace_state.project_sessions.get(&self.project).into_iter().flatten())
            .find(|info| info.id == id && info.is_user_navigable() && !info.directory.is_empty())
    }

    fn local_draft(&self, app: &App, id: &str) -> bool {
        app.session_state.session_runtime_states.get(id).is_some_and(|runtime| {
            runtime.has_reopenable_draft()
                && runtime.draft.as_ref().is_some_and(|draft| draft.project_path == self.project)
        })
    }

    fn available(&self, app: &App) -> bool {
        self.gateway_user_generation == app.session_state.gateway_user_generation
            && self
                .session
                .as_deref()
                .is_none_or(|id| self.info(app, id).is_some() || self.local_draft(app, id))
    }

    fn restore(&self, app: &mut App) -> Task<Message> {
        if app.navigation_tabs.project_path.as_ref() != Some(&self.project)
            || app.session_state.active_session_id == self.session
        {
            return Task::none();
        }
        if let Some(id) = self.session.as_ref() {
            let info = self.info(app, id).cloned();
            if info.is_some() || self.local_draft(app, id) {
                return project::open_project_session(
                    app,
                    self.project.clone(),
                    id.clone(),
                    info,
                    None,
                );
            }
            return Task::none();
        }
        app.stash_active_session_view();
        project::open_session_draft(app, self.project.clone(), self.project.clone())
    }
}

fn restore_usage(
    app: &mut App,
    tab: Option<desktop_usage::center::state::DetailTab>,
) -> Task<Message> {
    use desktop_usage::center::{event::Event, range_picker::Preset};
    let Some(tab) = tab else {
        return view::update(app, ViewMessage::UsageCenter(Event::Close));
    };
    let open = if app.usage_center.open {
        Task::none()
    } else {
        view::update(app, ViewMessage::UsageCenter(Event::Load(Preset::Today)))
    };
    Task::batch([open, view::update(app, ViewMessage::UsageCenter(Event::Tab(tab)))])
}

fn restore_knowledge(app: &mut App, target: Option<&Dataset>) -> Task<Message> {
    use knowledge_tool::{KnowledgeToolMessage as Event, update};
    let Some(target) = target else {
        return update(app, Event::ShowDatasetList);
    };
    let dataset = if app.knowledge.showing_dataset_list
        || app.knowledge.selected_dataset_id.as_ref() != Some(&target.id)
    {
        update(app, Event::SelectDataset(target.id.clone()))
    } else {
        Task::none()
    };
    let tab = if app.knowledge.active_tab != target.tab {
        update(app, Event::SelectTab(target.tab))
    } else {
        Task::none()
    };
    let document = match &target.document {
        Some(id)
            if (!app.knowledge.document_preview_open
                || app.knowledge.selected_document_id.as_ref() != Some(id))
                && app.knowledge.documents.iter().any(|document| document.id == *id) =>
        {
            update(app, Event::LoadDocumentChunks(id.clone()))
        }
        None if app.knowledge.document_preview_open => update(app, Event::CloseDocumentPreview),
        _ => Task::none(),
    };
    Task::batch([dataset, tab, document])
}

pub(super) fn blocked(app: &App) -> bool {
    if app.navigation_panels.show_system_settings {
        return false;
    }
    match crate::app::resource_tabs::apps::content_screen(app) {
        Screen::Knowledge => {
            app.knowledge.create_dataset_modal_open
                || app.knowledge.pending_delete_dataset_id.is_some()
                || app.knowledge.pending_delete_document_id.is_some()
                || app.knowledge.rename_document_id.is_some()
        }
        Screen::Cron => {
            app.cron_settings.show_add_modal
                || app.cron_settings.editing_job_id.is_some()
                || app.cron_settings.delete_target.is_some()
        }
        Screen::ThirdPartyAgents => third_party::blocked(app),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::DigitalEmployees => crate::app::digital_employees::history::blocked(app),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::GitWorkbench => crate::app::git_workbench::history::blocked(app),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::CliWorkbench => app.cli_workbench.has_dialog(),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::ExpertHub | Screen::ShijuSkills | Screen::ShijuApps => catalog::blocked(app),
        _ => false,
    }
}
