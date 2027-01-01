use crate::app::message::{
    shiju_apps::{self, ShijuAppsMessage as AppEvent},
    skill_hub::{self, SkillHubMessage as SkillEvent},
};
use crate::app::{App, Message, Screen};
use desktop_app_launch::{ShijuAppDetailTarget, ShijuAppsLoadState, ShijuAppsState, ShijuAppsTab};
use desktop_expert_hub::message::{knowledge::KnowledgeMessage, public::PublicSkillMessage};
use desktop_skill_hub::skill_hub::{
    ExpertHubSection, LoadState, PublicDetailTarget, PublicSkillTab, SkillTab,
};
use iced::Task;

#[derive(Clone, PartialEq, Eq)]
pub(in crate::app::page_history) struct Page {
    account: Option<String>,
    route: Route,
}

#[derive(Clone, PartialEq, Eq)]
enum Route {
    Expert(ExpertHubSection),
    Public(ExpertHubSection, PublicSkillTab, Option<PublicContent>),
    Knowledge(Option<String>, Option<(String, String)>),
    Skills(SkillTab, Option<u64>),
    Apps(ShijuAppsTab, Option<AppDetail>),
}

#[derive(Clone, PartialEq, Eq)]
enum PublicContent {
    Installed,
    Detail(PublicDetailTarget),
}

#[derive(Clone, PartialEq, Eq)]
enum AppDetail {
    Store(String),
    Installed(String),
    Featured(String),
    Created(String),
}

impl Page {
    pub(super) fn current(app: &App, screen: Screen) -> Self {
        let state = &app.expert_hub;
        let route = match screen {
            Screen::ShijuApps => {
                Route::Apps(app.shiju_apps.tab, AppDetail::current(&app.shiju_apps))
            }
            Screen::ShijuSkills => {
                Route::Skills(state.skill_tab, state.detail.as_ref().map(|detail| detail.skill_id))
            }
            _ => match state.section {
                ExpertHubSection::Experts | ExpertHubSection::Skills => {
                    let market = &state.public_market;
                    let content =
                        if state.section == ExpertHubSection::Skills && market.installed_open {
                            Some(PublicContent::Installed)
                        } else {
                            market
                                .detail
                                .as_ref()
                                .map(|detail| PublicContent::Detail(detail.target.clone()))
                        };
                    Route::Public(state.section, market.tab, content)
                }
                ExpertHubSection::Knowledge => Route::Knowledge(
                    state.knowledge.selected_base.clone(),
                    state
                        .knowledge
                        .reader
                        .as_ref()
                        .map(|reader| (reader.kb_zid.clone(), reader.doc_zid.clone())),
                ),
                section => Route::Expert(section),
            },
        };
        Self { account: app.account.active_account().map(|account| account.id().to_owned()), route }
    }

    pub(super) fn available(&self, app: &App) -> bool {
        self.account.as_deref() == app.account.active_account().map(|account| account.id())
            && match &self.route {
                Route::Apps(_, Some(detail)) => detail.resolve(&app.shiju_apps).is_some(),
                Route::Public(_, _, Some(PublicContent::Detail(detail))) => {
                    let market = &app.expert_hub.public_market;
                    market.current_source.as_deref() == Some(detail.source())
                        || matches!(&market.sources, LoadState::Loaded(sources) if sources.iter().any(|source| source.source == detail.source()))
                }
                Route::Knowledge(Some(base), _) => {
                    app.expert_hub.knowledge.bases.items.iter().any(|item| item.kb_zid == *base)
                }
                _ => true,
            }
    }

    pub(super) fn restore(&self, app: &mut App) -> Task<Message> {
        match &self.route {
            Route::Expert(section) => select_section(app, *section),
            Route::Public(section, tab, content) => {
                restore_public(app, *section, *tab, content.as_ref())
            }
            Route::Knowledge(base, reader) => {
                restore_knowledge(app, base.as_deref(), reader.as_ref())
            }
            Route::Skills(tab, id) => {
                let select = if app.expert_hub.skill_tab == *tab {
                    Task::none()
                } else {
                    skill_hub::update(app, SkillEvent::SelectSkillTab(*tab))
                };
                let current = app.expert_hub.detail.as_ref().map(|detail| detail.skill_id);
                let detail = if current == *id {
                    Task::none()
                } else {
                    skill_hub::update(
                        app,
                        id.map_or(SkillEvent::CloseSkillDetail, SkillEvent::OpenSkillDetail),
                    )
                };
                Task::batch([select, detail])
            }
            Route::Apps(tab, detail) => {
                if app.shiju_app_preview.is_some() {
                    crate::app::shiju_apps::preview::close(app);
                }
                let select = if app.shiju_apps.tab == *tab {
                    Task::none()
                } else {
                    shiju_apps::update(app, AppEvent::SelectTab(*tab))
                };
                let target = detail.as_ref().and_then(|detail| detail.resolve(&app.shiju_apps));
                let detail = if app.shiju_apps.detail == target {
                    Task::none()
                } else {
                    shiju_apps::update(
                        app,
                        target.map_or(AppEvent::CloseDetail, AppEvent::OpenDetail),
                    )
                };
                Task::batch([select, detail])
            }
        }
    }

    pub(super) fn loading_from(&self, current: &Self, app: &App) -> Option<bool> {
        match (&self.route, &current.route) {
            (Route::Knowledge(base, Some(_)), Route::Knowledge(current_base, None))
                if base == current_base && self.account == current.account =>
            {
                Some(matches!(app.expert_hub.knowledge.documents.status, LoadState::Loading { .. }))
            }
            _ => None,
        }
    }
}

fn select_section(app: &mut App, section: ExpertHubSection) -> Task<Message> {
    if app.expert_hub.section == section {
        Task::none()
    } else {
        skill_hub::update(app, SkillEvent::SelectSection(section))
    }
}

fn restore_public(
    app: &mut App,
    section: ExpertHubSection,
    tab: PublicSkillTab,
    content: Option<&PublicContent>,
) -> Task<Message> {
    use PublicSkillMessage as Event;
    let section = select_section(app, section);
    let tab = if app.expert_hub.public_market.tab == tab {
        Task::none()
    } else {
        skill_hub::update(app, SkillEvent::Public(Event::SelectTab(tab)))
    };
    let source = match content {
        Some(PublicContent::Detail(detail))
            if app.expert_hub.public_market.current_source.as_deref() != Some(detail.source()) =>
        {
            skill_hub::update(
                app,
                SkillEvent::Public(Event::SelectSource(detail.source().to_owned())),
            )
        }
        _ => Task::none(),
    };
    let close_installed = if app.expert_hub.public_market.installed_open
        && content != Some(&PublicContent::Installed)
    {
        skill_hub::update(app, SkillEvent::Public(Event::CloseInstalled))
    } else {
        Task::none()
    };
    let state = &app.expert_hub.public_market;
    let event = match content {
        Some(PublicContent::Installed) if !state.installed_open => Some(Event::OpenInstalled),
        Some(PublicContent::Detail(target))
            if state.detail.as_ref().is_none_or(|detail| detail.target != *target) =>
        {
            Some(match target {
                PublicDetailTarget::Skill(locator) => Event::OpenSkillDetail(locator.clone()),
                PublicDetailTarget::Suite { source, slug } => {
                    Event::OpenSuiteDetail { source: source.clone(), slug: slug.clone() }
                }
            })
        }
        None if state.detail.is_some() => Some(Event::CloseDetail),
        _ => None,
    };
    let content =
        event.map_or_else(Task::none, |event| skill_hub::update(app, SkillEvent::Public(event)));
    Task::batch([section, tab, source, close_installed, content])
}

fn restore_knowledge(
    app: &mut App,
    base: Option<&str>,
    reader: Option<&(String, String)>,
) -> Task<Message> {
    use KnowledgeMessage as Event;
    let section = select_section(app, ExpertHubSection::Knowledge);
    let state = &app.expert_hub.knowledge;
    let select = if state.selected_base.as_deref() == base {
        Task::none()
    } else {
        let event = base.map_or_else(
            || Event::SearchBases(state.bases.query.q.clone()),
            |id| Event::SelectBase(id.to_owned()),
        );
        skill_hub::update(app, SkillEvent::Knowledge(event))
    };
    let current = app.expert_hub.knowledge.reader.as_ref();
    let event = match reader {
        Some((kb, doc))
            if current.is_none_or(|current| current.kb_zid != *kb || current.doc_zid != *doc) =>
        {
            Some(Event::OpenReader { kb: kb.clone(), doc: doc.clone() })
        }
        None if current.is_some() => Some(Event::CloseReader),
        _ => None,
    };
    let reader =
        event.map_or_else(Task::none, |event| skill_hub::update(app, SkillEvent::Knowledge(event)));
    Task::batch([section, select, reader])
}

impl AppDetail {
    fn current(state: &ShijuAppsState) -> Option<Self> {
        use ShijuAppDetailTarget as Target;
        use ShijuAppsLoadState::Loaded;
        match state.detail? {
            Target::Store(index) => match &state.store {
                Loaded(list) => Some(Self::Store(list.apps.get(index)?.app_id.clone())),
                _ => None,
            },
            Target::Mine(index) => match &state.mine {
                Loaded(list) => {
                    Some(Self::Installed(list.apps.get(index)?.installation_id.clone()))
                }
                _ => None,
            },
            Target::Featured(index) => match &state.featured {
                Loaded(list) => Some(Self::Featured(list.get(index)?.app.installation_id.clone())),
                _ => None,
            },
            Target::Created(index) => match &state.created {
                Loaded(list) => Some(Self::Created(list.get(index)?.app_zid.clone())),
                _ => None,
            },
        }
    }

    fn resolve(&self, state: &ShijuAppsState) -> Option<ShijuAppDetailTarget> {
        use ShijuAppDetailTarget as Target;
        use ShijuAppsLoadState::Loaded;
        match (self, &state.store, &state.mine, &state.featured, &state.created) {
            (Self::Store(id), Loaded(list), ..) => {
                list.apps.iter().position(|item| item.app_id == *id).map(Target::Store)
            }
            (Self::Installed(id), _, Loaded(list), ..) => {
                list.apps.iter().position(|item| item.installation_id == *id).map(Target::Mine)
            }
            (Self::Featured(id), _, _, Loaded(list), _) => {
                list.iter().position(|item| item.app.installation_id == *id).map(Target::Featured)
            }
            (Self::Created(id), _, _, _, Loaded(list)) => {
                list.iter().position(|item| item.app_zid == *id).map(Target::Created)
            }
            _ => None,
        }
    }
}

pub(super) fn blocked(app: &App) -> bool {
    let hub = &app.expert_hub;
    match crate::app::resource_tabs::apps::content_screen(app) {
        Screen::ExpertHub => {
            hub.public_market.delete_confirmation_open
                || hub.public_market.batch_action.is_some()
                || hub.public_market.detail.as_ref().is_some_and(|detail| {
                    detail.install_confirmation_open || detail.install_is_busy()
                })
        }
        Screen::ShijuSkills => {
            hub.action.is_some()
                || hub.maintained_action.is_some()
                || hub.version_confirmation.is_some()
        }
        Screen::ShijuApps => {
            app.shiju_apps.copy_form.is_some()
                || app.shiju_apps.changing_binding
                || app.shiju_apps.action.is_some()
        }
        _ => false,
    }
}
