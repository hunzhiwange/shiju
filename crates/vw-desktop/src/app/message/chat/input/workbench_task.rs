use desktop_chat_input::input_panel::workbench_task_shortcut as shortcut;
use desktop_session::message::chat::input::popovers::{
    WorkbenchTaskAgent, WorkbenchTaskAgentCatalog as Catalog, WorkbenchTaskSchedulerPage as Page,
};
use iced::Task;
use iced::widget::{Id, operation, scrollable::AbsoluteOffset, text_editor};
use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_types::cli_workbench::{CliWorkbenchErrorCode as Code, StartCliWorkbenchSession};

use crate::app::cli_workbench::{self, Event};
use crate::app::i18n::I18n;
use crate::app::message::{ChatMessage, SettingsMessage};
use crate::app::state::ToastKind;
use crate::app::{App, Message};

pub(super) fn set_page(app: &mut App, page: Option<Page>) -> Task<Message> {
    let popovers = &mut app.session_state.input_popovers;
    if !popovers.media_shortcuts {
        return Task::none();
    }
    if matches!(page, Some(Page::NativeCodex { .. })) {
        popovers.workbench_task_scheduler = page;
        return operation::focus(Id::new(shortcut::NATIVE_TASK_EDITOR_ID));
    }
    let was_searching = matches!(popovers.workbench_task_scheduler, Some(Page::Models { .. }));
    let searching = matches!(page, Some(Page::Models { .. }));
    let loading = match &page {
        Some(Page::Agents { source, catalog: Catalog::Loading(id) }) => Some((*source, id.clone())),
        _ => None,
    };
    popovers.workbench_task_scheduler = page;
    if let Some((source, id)) = loading {
        return load_agents(app, source, id);
    }

    match (was_searching, searching) {
        (false, true) => {
            let focus = operation::focus(Id::new(shortcut::SEARCH_ID));
            if app.model_settings.providers.is_empty() && !app.model_settings.loading {
                Task::batch([focus, Task::done(Message::Settings(SettingsMessage::ModelsRefresh))])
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

pub(super) fn edit_native_task(app: &mut App, action: text_editor::Action) -> Task<Message> {
    if let Some(Page::NativeCodex { editor, submission: None }) =
        &mut app.session_state.input_popovers.workbench_task_scheduler
    {
        editor.perform(action);
    }
    Task::none()
}

pub(super) fn publish_native_task(app: &mut App) -> Task<Message> {
    let directory = app.session_state.active_session_id.as_deref()
        .and_then(|id| app.known_session_directory(id))
        .or_else(|| app.navigation_tabs.project_path.clone());
    let Some(Page::NativeCodex { editor, submission }) =
        &mut app.session_state.input_popovers.workbench_task_scheduler
    else {
        return Task::none();
    };
    let prompt = editor.text().to_string();
    if submission.is_some() || prompt.trim().is_empty() {
        return Task::none();
    }
    let Some(directory) = directory else {
        return app.show_localized_toast(ToastKind::Error, "请先打开工作台项目", vec![]);
    };
    let id = Id::unique();
    *submission = Some(id.clone());
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            let client = client.map_err(|_| cli_workbench::error_label(Code::Disconnected))?;
            let project = client.cli_workbench_registered_project(&directory).await
                .map_err(|error| cli_workbench::error_label(error.code))?
                .ok_or("请先打开工作台项目")?;
            let request = StartCliWorkbenchSession {
                target: cli_workbench::native_codex_target(),
                directory: Some(directory),
                ssh_surface: None,
                acp: None,
                auto_resume: false,
                initial_prompt: Some(prompt),
            };
            let session = client.cli_workbench_start(&project, &request).await
                .map_err(|error| cli_workbench::error_label(error.code))?;
            if session.project_id != project || session.target != request.target {
                return Err("网关返回无效的工作台会话");
            }
            Ok(session)
        },
        move |result| Message::CliWorkbench(Event::NativeTaskPublished(id.clone(), result)),
    )
}

fn load_agents(app: &App, source: AcpModelSource, id: Id) -> Task<Message> {
    let directory = app
        .session_state
        .active_session_id
        .as_deref()
        .and_then(|id| app.known_session_directory(id))
        .or_else(|| app.navigation_tabs.project_path.clone());
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            let client = client.map_err(|_| ())?;
            let agents =
                crate::app::cli_workbench::load_agent_profiles(client, directory.as_deref(), None)
                    .await?;
            Ok(agents
                .into_iter()
                .filter(|agent| agent.supports(source))
                .map(|agent| WorkbenchTaskAgent { label: agent.label().to_owned(), key: agent.key })
                .collect())
        },
        move |result| Message::Chat(ChatMessage::WorkbenchTaskAgentsLoaded(id.clone(), result)),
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
    super::append_media_prompt(app, prompt, None, None)
}
