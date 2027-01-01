use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{LazyLock, Mutex};

use crate::app::components::input_panel::MODEL_POPOVER_SCROLL_ID;
use crate::app::config;
use desktop_settings_providers::state::ProviderModelsSummary;
use crate::app::{App, Message};
use iced::Task;

use super::messages::SettingsMessage;

type CachedModelCatalog = (Vec<ProviderModelsSummary>, Option<String>);

const MAX_CACHED_MODEL_CATALOGS: usize = 12;

#[derive(Default)]
struct ModelCatalogCache {
    entries: HashMap<Option<String>, CachedModelCatalog>,
    order: VecDeque<Option<String>>,
    in_flight: HashSet<Option<String>>,
}

impl ModelCatalogCache {
    fn touch(&mut self, directory: &Option<String>) {
        if let Some(pos) = self.order.iter().position(|item| item == directory) {
            self.order.remove(pos);
        }
        self.order.push_back(directory.clone());
    }

    fn get(&mut self, directory: &Option<String>) -> Option<CachedModelCatalog> {
        let entry = self.entries.get(directory).cloned()?;
        self.touch(directory);
        Some(entry)
    }

    fn insert(&mut self, directory: Option<String>, value: CachedModelCatalog) {
        self.entries.insert(directory.clone(), value);
        self.touch(&directory);
        while self.entries.len() > MAX_CACHED_MODEL_CATALOGS {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }
}

static MODEL_CATALOG_CACHE: LazyLock<Mutex<ModelCatalogCache>> =
    LazyLock::new(|| Mutex::new(ModelCatalogCache::default()));

fn cached_catalog(directory: &Option<String>) -> Option<CachedModelCatalog> {
    let mut cache = MODEL_CATALOG_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.get(directory)
}

fn cache_catalog(
    directory: Option<String>,
    providers: Vec<ProviderModelsSummary>,
    default_model: Option<String>,
) {
    let mut cache = MODEL_CATALOG_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.insert(directory, (providers, default_model));
}

fn finish_in_flight(directory: &Option<String>) {
    let mut cache = MODEL_CATALOG_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.in_flight.remove(directory);
}

fn try_begin_in_flight(directory: &Option<String>, force: bool) -> bool {
    let mut cache = MODEL_CATALOG_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if !force && cache.in_flight.contains(directory) {
        return false;
    }
    cache.in_flight.insert(directory.clone());
    true
}

fn persist_status_effect(
    app: &mut App,
    effect: desktop_settings_providers::models::ModelEffect,
) -> Task<Message> {
    let Some(save) =
        desktop_settings_providers::model_update::persist_status_effect(
            &mut app.model_settings,
            effect,
            config::gateway_client_endpoint(),
        )
    else {
        return Task::none();
    };
    let directory = app.model_settings.catalog_directory.clone();
    save.map(move |message| map_model_result(message, directory.clone()))
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod models_tests;

pub(crate) fn model_catalog_directory(app: &App) -> Option<String> {
    let project = app.navigation_tabs.project_path.as_deref();
    let known = app
        .session_state
        .active_session_id
        .as_deref()
        .and_then(|id| app.known_session_directory(id))
        .or_else(|| {
            app.current_session_runtime_ref()
                .and_then(|runtime| runtime.draft.as_ref())
                .filter(|draft| project == Some(draft.project_path.as_str()))
                .map(|draft| draft.directory.clone())
        });
    desktop_session::message::chat::stream::projection::directory_for_save(known, project)
}

pub(crate) fn models_refresh_task(app: &mut App) -> Task<Message> {
    load_models_task(app, false)
}

fn load_models_task(app: &mut App, refresh: bool) -> Task<Message> {
    let directory = model_catalog_directory(app);
    let directory_changed = app.model_settings.catalog_directory != directory;
    if !refresh && !directory_changed && app.model_settings.loading {
        return Task::none();
    }
    if directory_changed {
        if let Some((providers, default_model)) = cached_catalog(&directory) {
            app.model_settings.providers = providers;
            app.model_settings.default_model = default_model;
            app.model_settings.catalog_directory.clone_from(&directory);
            app.model_settings.loading = false;
        } else {
            app.model_settings.providers.clear();
            app.model_settings.default_model = None;
            app.model_settings.catalog_directory.clone_from(&directory);
            app.model_settings.loading = true;
        }
    } else if app.model_settings.providers.is_empty()
        && let Some((providers, default_model)) = cached_catalog(&directory)
    {
        app.model_settings.providers = providers;
        app.model_settings.default_model = default_model;
        app.model_settings.loading = false;
    } else if refresh || app.model_settings.providers.is_empty() {
        app.model_settings.loading = true;
    }
    if !try_begin_in_flight(&directory, refresh) {
        return Task::none();
    }
    let endpoint = config::gateway_client_endpoint();
    let request_directory = directory.clone();
    Task::perform(
        async move {
            desktop_settings_providers::model_tasks::load_models_for_directory(
                endpoint,
                request_directory.as_deref(),
                refresh,
            )
            .await
        },
        move |res| Message::Settings(Box::new(SettingsMessage::ModelsRefreshed(directory.clone(), res))),
    )
}

pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
    use desktop_settings_providers::models as domain;
    let message = match message {
        SettingsMessage::ModelsRefresh => domain::ModelMessage::ModelsRefresh,
        SettingsMessage::ModelsRefreshed(directory, result) => {
            finish_in_flight(&directory);
            if let Ok(catalog) = &result {
                cache_catalog(
                    directory.clone(),
                    catalog.providers.clone(),
                    catalog.default_model.clone(),
                );
            }
            if directory != model_catalog_directory(app) {
                if app.model_settings.catalog_directory == directory {
                    app.model_settings.loading = false;
                }
                return Task::none();
            }
            app.model_settings.catalog_directory = directory;
            domain::ModelMessage::ModelsRefreshed(result)
        }
        SettingsMessage::ModelQueryChanged(v0) => domain::ModelMessage::ModelQueryChanged(v0),
        SettingsMessage::ModelCapabilityFilterSelected(filter) => {
            domain::ModelMessage::ModelCapabilityFilterSelected(filter)
        }
        SettingsMessage::ModelToggle(v0, v1, v2) => domain::ModelMessage::ModelToggle(v0, v1, v2),
        SettingsMessage::ModelsSetAll(v0) => domain::ModelMessage::ModelsSetAll(v0),
        SettingsMessage::ProviderModelsSetAll(v0, v1) => {
            domain::ModelMessage::ProviderModelsSetAll(v0, v1)
        }
        SettingsMessage::ProviderModelsReset(v0) => domain::ModelMessage::ProviderModelsReset(v0),
        SettingsMessage::ProviderModelsResetCompleted(directory, changes, result) => {
            if let Ok(catalog) = &result {
                cache_catalog(
                    directory.clone(),
                    catalog.providers.clone(),
                    catalog.default_model.clone(),
                );
            }
            if directory != model_catalog_directory(app) {
                app.model_settings.saving = false;
                return Task::none();
            }
            domain::ModelMessage::ProviderModelsResetCompleted(changes, result)
        }
        SettingsMessage::ProviderModelsExpansionToggled(v0) => {
            domain::ModelMessage::ProviderModelsExpansionToggled(v0)
        }
        SettingsMessage::ModelStatusesSaved(v0, v1) => {
            domain::ModelMessage::ModelStatusesSaved(v0, v1)
        }
        SettingsMessage::ModelDetailOpen(v0, v1) => domain::ModelMessage::ModelDetailOpen(v0, v1),
        SettingsMessage::ModelDetailClose => domain::ModelMessage::ModelDetailClose,
        SettingsMessage::ModelDetailToggleRaw => domain::ModelMessage::ModelDetailToggleRaw,
        _ => return Task::none(),
    };
    let saved_changes = match &message {
        domain::ModelMessage::ModelStatusesSaved(changes, Ok(()))
        | domain::ModelMessage::ProviderModelsResetCompleted(changes, Ok(_)) => Some(changes),
        _ => None,
    };
    let clear_model = saved_changes.is_some_and(|changes| {
        domain::changes_disable_selected_model(&app.session_state.model, changes)
    });
    let reload = matches!(&message, domain::ModelMessage::ModelStatusesSaved(_, Ok(())));
    match domain::update(&mut app.model_settings, message) {
        domain::ModelEffect::None if clear_model => {
            let disabled = std::mem::take(&mut app.session_state.model);
            let draft = app.get_session_runtime_mut("__empty__");
            if draft.model == disabled {
                draft.model.clear();
            }
            if draft.task_mode_model == disabled {
                draft.task_mode_model.clear();
            }
            let save = app.save_chat_model_preferences(String::new());
            if reload { Task::batch([save, models_refresh_task(app)]) } else { save }
        }
        domain::ModelEffect::None if reload => models_refresh_task(app),
        domain::ModelEffect::None => Task::none(),
        domain::ModelEffect::Refresh => load_models_task(app, true),
        effect @ domain::ModelEffect::Save(_) => persist_status_effect(app, effect),
        effect @ domain::ModelEffect::Reset(_, _) => persist_status_effect(app, effect),
        domain::ModelEffect::QueryChanged if app.popover_visibility.model => {
            iced::widget::operation::scroll_to(
                iced::widget::Id::new(MODEL_POPOVER_SCROLL_ID),
                iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
            )
        }
        domain::ModelEffect::QueryChanged => Task::none(),
    }
}

fn map_model_result(
    message: desktop_settings_providers::models::ModelMessage,
    directory: Option<String>,
) -> Message {
    use desktop_settings_providers::models::ModelMessage as Local;
    Message::Settings(Box::new(match message {
        Local::ModelStatusesSaved(changes, result) => {
            SettingsMessage::ModelStatusesSaved(changes, result)
        }
        Local::ProviderModelsResetCompleted(changes, result) => {
            SettingsMessage::ProviderModelsResetCompleted(directory, changes, result)
        }
        _ => unreachable!("model persistence only returns save completion messages"),
    }))
}
