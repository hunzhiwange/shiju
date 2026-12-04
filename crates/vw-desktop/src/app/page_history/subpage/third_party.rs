use crate::app::components::external_sessions::{self, Event};
use crate::app::message::settings::apps_catalog::{self, AppsCatalogMessage as Catalog};
use crate::app::views::usage::center as usage;
use crate::app::{App, Message};
use desktop_apps_ui::catalog_state::AgentWorkspaceTab;
use desktop_ui_controls::settings_navigation::ThirdPartyPage;
use desktop_usage::center::state::DetailTab;
use iced::Task;
use vw_api_app_identity::AppId;
use vw_api_external_session::ExternalSessionIdentity;

#[derive(Clone, PartialEq, Eq)]
pub(in crate::app::page_history) enum Page {
    Section(ThirdPartyPage),
    App(ThirdPartyPage, AppId, AgentWorkspaceTab),
    Reader(ExternalSessionIdentity),
    Usage(DetailTab),
}

impl Page {
    pub(super) fn current(app: &App) -> Self {
        let state = &app.apps_catalog;
        if usage::is_visible(app) {
            return Self::Usage(app.usage_center.tab);
        }
        match state.third_party_page {
            ThirdPartyPage::Sessions => state
                .external_sessions
                .reader
                .as_ref()
                .map_or(Self::Section(ThirdPartyPage::Sessions), |reader| {
                    Self::Reader(reader.identity.clone())
                }),
            page @ (ThirdPartyPage::Agents | ThirdPartyPage::AppsCatalog) => state
                .expanded
                .map_or(Self::Section(page), |id| Self::App(page, id, state.agent_workspace_tab)),
            page => Self::Section(page),
        }
    }

    pub(super) fn available(&self, app: &App) -> bool {
        match self {
            Self::Reader(identity) => {
                let project = vw_api_transport::local_settings_project(
                    app.workspace_state.project_id.as_deref(),
                );
                identity.target_host == app.apps_catalog.host
                    && identity.scope.project_id().as_ref() == project
            }
            Self::App(_, id, _) => app.apps_catalog.rows.iter().any(|row| row.entry.id == *id),
            _ => true,
        }
    }

    pub(super) fn restore(&self, app: &mut App) -> Task<Message> {
        if let Self::Usage(tab) = self {
            return super::restore_usage(app, Some(*tab));
        }
        let page = match self {
            Self::Section(page) | Self::App(page, ..) => *page,
            Self::Reader(_) => ThirdPartyPage::Sessions,
            Self::Usage(_) => unreachable!(),
        };
        let select = if app.apps_catalog.third_party_page != page || app.usage_center.open {
            apps_catalog::update(app, Catalog::Navigate(page))
        } else {
            Task::none()
        };
        let content = match self {
            Self::Reader(identity) => restore_reader(app, identity),
            Self::Section(ThirdPartyPage::Sessions)
                if app.apps_catalog.external_sessions.reader.is_some() =>
            {
                external_sessions::update(app, Event::Back)
            }
            Self::Section(ThirdPartyPage::Agents | ThirdPartyPage::AppsCatalog) => {
                app.apps_catalog.expanded.map_or_else(Task::none, |id| {
                    apps_catalog::update(app, Catalog::ToggleDetails(id))
                })
            }
            Self::App(page, id, tab) => {
                let select_app = if app.apps_catalog.expanded == Some(*id) {
                    Task::none()
                } else if *page == ThirdPartyPage::Agents {
                    apps_catalog::update(app, Catalog::SelectApp(*id))
                } else {
                    apps_catalog::update(app, Catalog::ToggleDetails(*id))
                };
                let select_tab = if *page == ThirdPartyPage::Agents
                    && app.apps_catalog.agent_workspace_tab != *tab
                {
                    apps_catalog::update(app, Catalog::AgentWorkspaceTab(*tab))
                } else {
                    Task::none()
                };
                Task::batch([select_app, select_tab])
            }
            _ => Task::none(),
        };
        Task::batch([select, content])
    }

    pub(super) fn loading_from(&self, current: &Self, app: &App) -> Option<bool> {
        (matches!(self, Self::Reader(_)) && *current == Self::Section(ThirdPartyPage::Sessions))
            .then_some(app.apps_catalog.external_sessions.busy)
    }
}

fn restore_reader(app: &mut App, id: &ExternalSessionIdentity) -> Task<Message> {
    let state = &app.apps_catalog.external_sessions;
    if state.reader.as_ref().is_some_and(|reader| reader.identity == *id) {
        return Task::none();
    }
    if state.page.as_ref().is_some_and(|page| {
        page.sessions.iter().any(|session| session.identity == *id && session.capabilities.read)
    }) {
        return external_sessions::update(app, Event::Read(id.clone()));
    }
    if state.provider != Some(id.provider) {
        return external_sessions::update(app, Event::Provider(Some(id.provider)));
    }
    Task::none()
}

pub(super) fn blocked(app: &App) -> bool {
    let deletion = &app.apps_catalog.external_sessions.deletion;
    deletion.busy() || !deletion.pending.is_empty()
}
