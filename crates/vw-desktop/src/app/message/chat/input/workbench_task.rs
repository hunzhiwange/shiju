use desktop_chat_input::input_panel::workbench_task_shortcut as shortcut;
use desktop_session::message::chat::input::popovers::{
    WorkbenchTaskAgent, WorkbenchTaskAgentCatalog as Catalog, WorkbenchTaskMode as Mode,
    WorkbenchTaskSchedulerPage as Page,
};
use desktop_session::message::chat::{
    input::popovers::WorkbenchNativeEvent as Event,
    native::{Native, NativeAction, NativeScope},
};
use iced::Task;
use iced::widget::{Id, operation, scrollable::AbsoluteOffset};

use crate::app::i18n::I18n;
use crate::app::message::{ChatMessage, SettingsMessage};
use crate::app::state::ToastKind;
use crate::app::{App, Message};

use super::orchestration::WORKBENCH_SKILL;

pub(super) fn set_page(app: &mut App, page: Option<Page>) -> Task<Message> {
    let popovers = &mut app.session_state.input_popovers;
    if !popovers.media_shortcuts {
        return Task::none();
    }
    let was_searching = matches!(popovers.workbench_task_scheduler, Some(Page::Models { .. }));
    let searching = matches!(page, Some(Page::Models { .. }));
    let loading = match &page {
        Some(Page::Agents { mode, catalog: Catalog::Loading(id) }) => Some((*mode, id.clone())),
        _ => None,
    };
    popovers.workbench_task_scheduler = page;
    if let Some((mode, id)) = loading {
        return load_agents(app, mode, id);
    }

    match (was_searching, searching) {
        (false, true) => {
            let focus = operation::focus(Id::new(shortcut::SEARCH_ID));
            if app.model_settings.providers.is_empty() && !app.model_settings.loading {
                Task::batch([focus, Task::done(Message::Settings(Box::new(SettingsMessage::ModelsRefresh)))])
            } else {
                focus
            }
        }
        (true, true) => {
            operation::scroll_to(Id::new(shortcut::RESULTS_ID), AbsoluteOffset { x: 0.0, y: 0.0 })
        }
        (_, false) => Task::none(),
    }
}

fn task_directory(app: &App) -> Option<String> {
    super::file_search::composer_directory(app).map(str::to_owned)
}

fn load_agents(app: &App, mode: Mode, id: Id) -> Task<Message> {
    let directory = task_directory(app);
    let scope = shortcut_scope(app, String::new(), String::new());
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            let client = client.map_err(|_| ())?;
            let Some(directory) = directory.filter(|d| !d.is_empty()) else {
                return Ok(Vec::new());
            };
            let candidates =
                super::file_search::workbench::profiles(&client, &directory, &[mode], &[]).await?;
            Ok(candidates
                .into_iter()
                .map(|candidate| {
                    use session_ui_types::WorkbenchRuntime;
                    let native_scope = match candidate.target.runtime {
                        WorkbenchRuntime::NativeAcp { backend, .. } => Some(NativeScope {
                            agent: candidate.key.clone(),
                            backend,
                            ..scope.clone()
                        }),
                        _ => None,
                    };
                    WorkbenchTaskAgent { native_scope, label: candidate.label, key: candidate.key }
                })
                .collect())
        },
        move |result| Message::Chat(Box::new(ChatMessage::WorkbenchTaskAgentsLoaded(id.clone(), result))),
    )
}

pub(super) fn agents_loaded(
    app: &mut App,
    id: Id,
    result: Result<Vec<WorkbenchTaskAgent>, ()>,
) -> Task<Message> {
    if let Some(Page::Agents { catalog, .. }) =
        &mut app.session_state.input_popovers.workbench_task_scheduler
        && matches!(catalog, Catalog::Loading(current) if *current == id)
    {
        *catalog = match result {
            Ok(agents) => Catalog::Ready(agents),
            Err(()) => Catalog::Failed,
        };
    }
    Task::none()
}

pub(super) fn shortcut_scope(app: &App, agent: String, backend: String) -> NativeScope {
    let mut scope = NativeScope::draft(
        &crate::app::config::gateway_client_endpoint(), app.main_window_id,
        app.session_state.active_session_id.clone().unwrap_or_default(),
        None, task_directory(app), agent, backend,
    );
    scope.account_generation = app.session_state.gateway_user_generation;
    scope
}

pub(super) fn native(app: &mut App, event: Event) -> Task<Message> {
    let popovers = &app.session_state.input_popovers;
    if !popovers.media_shortcuts {
        return Task::none();
    }
    let agent = match (&popovers.workbench_task_scheduler, &event) {
        (Some(Page::Agents { mode: Mode::NATIVE_ACP, catalog: Catalog::Ready(agents) }), Event::Open(key)) => {
            let Some(agent) = agents.iter().find(|agent| agent.key == *key) else { return Task::none() };
            agent.clone()
        }
        (Some(Page::Native { agent, .. }), _) => agent.clone(),
        _ => return Task::none(),
    };
    let Some(old) = &agent.native_scope else { return Task::none() };
    let scope = shortcut_scope(app, agent.key.clone(), old.backend.clone());
    if old != &scope || scope.backend == "employee-acp" {
        return set_page(app, Some(Page::Modes));
    }
    let page = &mut app.session_state.input_popovers.workbench_task_scheduler;
    let opening = matches!(event, Event::Open(_));
    if opening {
        let mut state = Native::default();
        state.bind(&scope.backend);
        *page = Some(Page::Native { agent, state, query: String::new() });
    }
    let Some(Page::Native { state, query, .. }) = page else { return Task::none() };
    match event {
        Event::Open(_) => state.start(NativeAction::Load),
        Event::Change(change) => state.start(change),
        Event::Search(value) => {
            *query = value;
            return operation::scroll_to(Id::new(shortcut::RESULTS_ID), AbsoluteOffset { x: 0.0, y: 0.0 });
        }
        Event::Loaded(reply) => {
            state.apply_reply(&scope, reply);
            return Task::none();
        }
        Event::Confirm => {
            if !state.can_confirm_draft(&scope.backend) {
                return Task::none();
            }
            use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
            let encoded = match state.acp_native_selection() {
                Some(selection) => {
                    let Ok(bytes) = serde_json::to_vec(selection) else { return Task::none() };
                    Some(URL_SAFE_NO_PAD.encode(bytes))
                }
                None => None,
            };
            let i18n = I18n::new(app.general_settings.desktop_locale);
            let Some(prompt) = shortcut::native_task_prompt(i18n, &scope.agent, encoded.as_deref()) else {
                return app.show_localized_toast(ToastKind::Error, "无法确认原生选项", vec![]);
            };
            return super::select_bundled_skill(app, WORKBENCH_SKILL, prompt, None);
        }
    }
    let task = state.task(scope, crate::app::gateway_client())
        .map(|reply| Message::Chat(Box::new(ChatMessage::WorkbenchTaskNative(Event::Loaded(reply)))));
    if opening {
        Task::batch([operation::focus(Id::new(shortcut::SEARCH_ID)), task])
    } else {
        task
    }
}

pub(super) fn select_tui(app: &mut App, app_id: &str) -> Task<Message> {
    let popovers = &app.session_state.input_popovers;
    let available = matches!(
        &popovers.workbench_task_scheduler,
        Some(Page::Agents { mode: Mode::Tui, catalog: Catalog::Ready(agents) })
            if agents.iter().any(|agent| agent.key == app_id)
    );
    if !popovers.media_shortcuts || !available {
        return Task::none();
    }
    let Some(directory) = task_directory(app) else {
        return app.show_localized_toast(ToastKind::Error, "请先打开工作台项目", vec![]);
    };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let prompt = shortcut::tui_task_prompt(i18n, app_id, &directory);
    super::select_bundled_skill(app, WORKBENCH_SKILL, prompt, None)
}

pub(super) fn select_model(app: &mut App, model: Option<String>) -> Task<Message> {
    let popovers = &app.session_state.input_popovers;
    if !popovers.media_shortcuts {
        return Task::none();
    }
    let (Some(Page::Managed(agent)) | Some(Page::Models { agent, .. })) =
        &popovers.workbench_task_scheduler
    else {
        return Task::none();
    };
    let selected = model.or_else(|| app.chat_model_for_send(&app.current_session_runtime()));
    let Some(model) = selected
        .as_deref()
        .and_then(|model| shortcut::model_reference(model, &app.model_settings.providers))
    else {
        let page = Page::Models { agent: agent.clone(), query: String::new() };
        let picker = set_page(app, Some(page));
        let feedback = app.show_localized_toast(
            ToastKind::Info,
            "当前会话没有可沿用的模型，请指定投递模型。",
            vec![],
        );
        return Task::batch([picker, feedback]);
    };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let prompt = shortcut::acp_task_prompt(i18n, &agent.key, Some(&model));
    super::select_bundled_skill(app, WORKBENCH_SKILL, prompt, None)
}
