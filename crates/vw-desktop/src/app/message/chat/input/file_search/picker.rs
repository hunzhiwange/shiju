use super::{Choice, Insertion, MenuRow, current_menu, focus_input_editor, insert, workbench};
use crate::app::{
    App, Message,
    i18n::I18n,
    message::{ChatMessage, SettingsMessage, chat::input::workbench_task::shortcut_scope},
    state::ToastKind,
};
use desktop_assets::assets::Icon;
use desktop_chat_input::input_panel::{
    suggestions::{MentionPage as Step, MentionPicker, WorkbenchGroup},
    workbench_task_shortcut as shortcut,
};
use desktop_session::message::chat::{
    input::popovers::{
        MentionEvent, MentionModelEvent as Action, MentionRequest, MentionTarget as Target,
        WorkbenchCandidate as Candidate, WorkbenchNativeEvent as Event, WorkbenchTaskAgent,
        WorkbenchTaskMode as Mode, WorkbenchTaskSchedulerPage as Page,
    },
    native::{Native, NativeAction, NativeScope},
};
use iced::{
    Task,
    widget::{Id, operation, scrollable::AbsoluteOffset},
};
use session_ui_types::WorkbenchRuntime as Runtime;

pub(super) fn load(request: MentionRequest) -> Task<Message> {
    let client = crate::app::gateway_client();
    let directory = request.directory.clone();
    Task::perform(
        async move {
            let client = client.map_err(|_| ())?;
            workbench::profiles(&client, &directory, &Mode::ALL, &[]).await
        },
        move |result| {
            Message::Chat(Box::new(ChatMessage::Mention(MentionEvent::WorkbenchLoaded(
                request.clone(),
                result,
            ))))
        },
    )
}

// Keep each original target intact. In particular a terminal uses its app ID,
// while the corresponding ACP profile uses its agent key.
pub(super) fn group_profiles(profiles: Vec<Candidate>) -> Vec<WorkbenchGroup> {
    let mut groups: Vec<WorkbenchGroup> = Vec::new();
    let (terminals, agents): (Vec<_>, Vec<_>) =
        profiles.into_iter().partition(|c| c.mode() == Mode::Tui);
    for candidate in agents {
        if let Some(group) = groups.iter_mut().find(|g| g.primary.key == candidate.key) {
            group.alternatives.push(candidate);
        } else {
            groups.push(WorkbenchGroup { primary: candidate, alternatives: Vec::new() });
        }
    }
    for terminal in terminals {
        let preferred = |key: &str| key.strip_prefix("acp-") == Some(terminal.key.as_str());
        let group = groups
            .iter_mut()
            .filter(|group| match &group.primary.target.runtime {
                Runtime::ClientAcp { backend, .. } | Runtime::NativeAcp { backend, .. } => {
                    crate::app::cli_workbench::native_app_id(backend) == terminal.key
                }
                Runtime::Tui => false,
            })
            .min_by(|a, b| {
                preferred(&b.primary.key)
                    .cmp(&preferred(&a.primary.key))
                    .then_with(|| a.primary.key.cmp(&b.primary.key))
            });
        if let Some(group) = group {
            group.alternatives.push(terminal);
        } else {
            groups.push(WorkbenchGroup { primary: terminal, alternatives: Vec::new() });
        }
    }
    groups
}

pub(super) fn has_profile(app: &App, key: &str) -> bool {
    matches!(&app.input_suggestions.workbench, Some(Ok(groups))
        if groups.iter().any(|g| g.primary.key == key && g.primary.mode() != Mode::Tui))
}

pub(super) fn append_rows(app: &App, rows: &mut Vec<MenuRow>, query: &str, i18n: I18n) {
    let Some(result) = &app.input_suggestions.workbench else {
        if current_menu(app).is_some_and(|(request, _)| !request.directory.is_empty()) {
            rows.push(MenuRow {
                icon: None,
                label: i18n.__("加载中…").into(),
                detail: None,
                choice: None,
            });
        }
        return;
    };
    let Ok(groups) = result else {
        if !rows.iter().any(|row| row.choice == Some(Choice::Retry)) {
            rows.push(MenuRow {
                icon: Some(Icon::ArrowRepeat),
                label: i18n.__("重试").into(),
                detail: Some(i18n.__("加载失败").into()),
                choice: Some(Choice::Retry),
            });
        }
        return;
    };
    for (index, group) in groups.iter().enumerate() {
        if !group.candidates().any(|c| {
            [c.label.as_str(), c.key.as_str(), i18n.__(c.mode().label())]
                .iter()
                .any(|s| s.to_lowercase().contains(query))
        }) {
            continue;
        }
        let agent = &group.primary;
        let detail = match (agent.mode(), group.alternatives.last().map(Candidate::mode)) {
            (Mode::Tui, _) => "TUI",
            (_, Some(Mode::Tui)) => "ACP · TUI",
            _ => "ACP",
        };
        rows.push(MenuRow {
            icon: Some(if agent.mode() == Mode::Tui {
                Icon::Terminal
            } else {
                super::agent_icon(app, &agent.key)
            }),
            label: format!("@{} · {}", agent.label, agent.key),
            detail: Some(detail.into()),
            choice: Some(Choice::Workbench(index)),
        });
    }
}

pub(super) fn choose_group(app: &mut App, request: &MentionRequest, index: usize) -> Task<Message> {
    let Some(Ok(groups)) = &app.input_suggestions.workbench else { return Task::none() };
    let Some(group) = groups.get(index) else { return Task::none() };
    let targets = group
        .candidates()
        .filter(|c| c.target.directory == request.directory)
        .cloned()
        .map(Target::Workbench)
        .collect();
    choose(app, targets)
}

pub(super) fn choose(app: &mut App, targets: Vec<Target>) -> Task<Message> {
    if targets.is_empty() {
        return Task::none();
    }
    let generation = app.current_session_runtime_mut().collaboration.begin_candidates();
    app.input_suggestions.mention_picker =
        Some(Box::new(MentionPicker { generation, targets, page: Step::Modes }));
    operation::focus(Id::new(shortcut::FIRST_MODE_ID))
}

fn native_task(
    state: &mut Native,
    scope: NativeScope,
    request: MentionRequest,
    generation: u64,
) -> Task<Message> {
    state.task(scope, crate::app::gateway_client()).map(move |reply| {
        Message::Chat(Box::new(ChatMessage::Mention(MentionEvent::Model(
            request.clone(),
            generation,
            Action::Native(Event::Loaded(reply)),
        ))))
    })
}

fn open_mode(app: &mut App, request: MentionRequest, index: usize) -> Task<Message> {
    let Some(picker) = app.input_suggestions.mention_picker.as_ref() else { return Task::none() };
    if !matches!(picker.page, Step::Modes) {
        return Task::none();
    }
    let Some(target) = picker.targets.get(index).cloned() else { return Task::none() };
    let generation = app.current_session_runtime_mut().collaboration.begin_candidates();
    let (page, task) = model_page(app, request, generation, index, target);
    if let Some(picker) = app.input_suggestions.mention_picker.as_mut() {
        picker.generation = generation;
        picker.page = page;
    }
    task
}

fn model_page(
    app: &App,
    request: MentionRequest,
    generation: u64,
    index: usize,
    target: Target,
) -> (Step, Task<Message>) {
    let fixed = || {
        (
            Step::Fixed { index, selected: false },
            operation::focus(Id::new(shortcut::FIXED_MODEL_ID)),
        )
    };
    let Target::Workbench(candidate) = target else { return fixed() };
    let mut agent =
        WorkbenchTaskAgent { key: candidate.key, label: candidate.label, native_scope: None };
    let (picker, load) = match candidate.target.runtime {
        Runtime::ClientAcp { .. } => {
            let refresh = if app.model_settings.providers.is_empty() && !app.model_settings.loading
            {
                Task::done(Message::Settings(Box::new(SettingsMessage::ModelsRefresh)))
            } else {
                Task::none()
            };
            (Page::Models { agent, query: String::new() }, refresh)
        }
        Runtime::NativeAcp { backend, .. } => {
            let mut scope = shortcut_scope(app, agent.key.clone(), backend.clone());
            scope.project = Some(candidate.target.project);
            let mut state = Native::default();
            state.bind(&backend);
            state.start(NativeAction::Load);
            agent.native_scope = Some(scope.clone());
            let load = native_task(&mut state, scope, request, generation);
            (Page::Native { agent, state, query: String::new() }, load)
        }
        Runtime::Tui => return fixed(),
    };
    (
        Step::Models { index, picker, selected: None },
        Task::batch([operation::focus(Id::new(shortcut::SEARCH_ID)), load]),
    )
}

pub(super) fn update(
    app: &mut App,
    request: MentionRequest,
    generation: u64,
    action: Action,
) -> Task<Message> {
    if !matches!(current_menu(app), Some((current, _)) if current == &request) {
        return Task::none();
    }
    let Some(picker) = app.input_suggestions.mention_picker.as_ref() else { return Task::none() };
    if picker.generation != generation {
        return Task::none();
    }
    if matches!(action, Action::Back) {
        if matches!(picker.page, Step::Modes) {
            app.input_suggestions.mention_picker = None;
            return focus_input_editor(app);
        }
        let generation = app.current_session_runtime_mut().collaboration.begin_candidates();
        if let Some(picker) = app.input_suggestions.mention_picker.as_mut() {
            picker.generation = generation;
            picker.page = Step::Modes;
        }
        return operation::focus(Id::new(shortcut::FIRST_MODE_ID));
    }
    let Some(runtime) = app.current_session_runtime_ref() else { return Task::none() };
    let draft = &runtime.collaboration;
    let cursor = runtime.input_editor.cursor();
    if !draft.is_current(generation)
        || draft.body() != runtime.input_editor.text()
        || cursor.selection.is_some()
        || !super::query_at_cursor(draft).is_some_and(|(_, caret)| {
            caret == desktop_session::session::agent::cursor_byte(draft.body(), cursor.position)
        })
    {
        app.input_suggestions.clear_files();
        return focus_input_editor(app);
    }
    if let Action::Mode(index) = action {
        return open_mode(app, request, index);
    }
    let current =
        matches!(action, Action::Client(None)).then(|| app.chat_model_for_send(runtime)).flatten();
    let Some(picker) = app.input_suggestions.mention_picker.as_deref_mut() else {
        return Task::none();
    };
    let reset_scroll =
        || operation::scroll_to(Id::new(shortcut::RESULTS_ID), AbsoluteOffset { x: 0.0, y: 0.0 });
    let Step::Models { index, picker: page, selected: pending } = &mut picker.page else {
        let Step::Fixed { index, selected } = &mut picker.page else { return Task::none() };
        match action {
            Action::FixedModel => {
                *selected = true;
                return operation::focus(Id::new(shortcut::CONFIRM_ID));
            }
            Action::Confirm if *selected => {}
            _ => return Task::none(),
        }
        let insertion = match picker.targets.get(*index) {
            Some(Target::Project(agent)) => Insertion::Agent(agent.clone()),
            Some(Target::Workbench(c)) if c.mode() == Mode::Tui => Insertion::Workbench(c.clone()),
            _ => return Task::none(),
        };
        return insert(app, insertion);
    };
    let Some(Target::Workbench(candidate)) = picker.targets.get_mut(*index) else {
        return Task::none();
    };
    match (page, action) {
        (Page::Models { query, .. }, Action::Search(value))
        | (Page::Native { query, .. }, Action::Native(Event::Search(value))) => {
            *query = value;
            return reset_scroll();
        }
        (Page::Models { .. }, Action::Client(selected)) => {
            let reference = selected
                .filter(|value| {
                    value.split_once('/').is_some_and(|(provider, id)| {
                        shortcut::selectable_models(&app.model_settings)
                            .any(|(p, model)| p.id == provider && model.id == id)
                    })
                })
                .or(current);
            let Some(reference) = reference
                .as_deref()
                .and_then(|s| shortcut::model_reference(s, &app.model_settings.providers))
            else {
                return app.show_localized_toast(ToastKind::Warning, "请重新选择模型", vec![]);
            };
            *pending = Some(reference);
            return operation::focus(Id::new(shortcut::CONFIRM_ID));
        }
        (Page::Models { .. }, Action::Confirm) => {
            let Runtime::ClientAcp { model, .. } = &mut candidate.target.runtime else {
                return Task::none();
            };
            let Some(reference) = pending.take() else { return Task::none() };
            *model = Some(reference);
        }
        (Page::Native { state, agent, .. }, Action::Native(event)) => {
            let Some(scope) = &agent.native_scope else { return Task::none() };
            match event {
                Event::Change(change) => {
                    state.start(change);
                    return native_task(state, scope.clone(), request, generation);
                }
                Event::Loaded(reply) => {
                    state.apply_reply(scope, reply);
                    return Task::none();
                }
                Event::Confirm if state.can_confirm_draft(&scope.backend) => {
                    let Runtime::NativeAcp { selection, .. } = &mut candidate.target.runtime else {
                        return Task::none();
                    };
                    *selection = state.acp_native_selection().cloned();
                }
                _ => return Task::none(),
            }
        }
        _ => return Task::none(),
    }
    let selected = candidate.clone();
    insert(app, Insertion::Workbench(selected))
}
