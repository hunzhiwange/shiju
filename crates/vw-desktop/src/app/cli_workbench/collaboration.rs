mod dispatch;
mod observe;
use super::{
    App, CliWorkbenchDeliveryCapability, CliWorkbenchTarget, Dialog, Message, SessionKey, Surface,
    Tab, Workbench, composer,
    update::{self, Action as Work},
    view::{View, control},
};
use crate::app::components::workbench_sidebar::vertical;
use desktop_chat_input::input_panel::input_editor::{AgentEdit, agent_tags::sync_content};
use desktop_chat_view::collaboration::{Graph, GraphAction, Target};
use desktop_ui_controls::system_settings_common::{
    settings_close_button, settings_modal_card, settings_modal_overlay_with_escape,
};
use iced::{
    Alignment, Element, Length, Task,
    widget::{Id, column, container, operation, row, text, text_editor},
    window,
};
pub(super) use observe::RunRef;
use session_ui_types::CollaborationDraft;
use std::collections::HashMap;
use vw_api_session::CollaborationRun;
use vw_api_session::CollaborationSnapshot;
use vw_api_session::{CollaborationAgent, CollaborationCatalog, CollaborationError};
use vw_api_types::cli_workbench::CliWorkbenchDraft;
use vw_gateway_client::CollaborationClientError;

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum Source {
    Chat(Option<String>),
    Local(Option<u64>),
    Gateway(Option<String>),
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    pub(super) window: window::Id,
    pub(super) surface: Surface,
    pub(super) project: String,
    pub(super) directory: String,
    pub(super) layout: u64,
    pub(super) source: Source,
    pub(super) scope: u64,
}

impl Key {
    pub(super) fn current(&self, state: &Workbench, window: window::Id) -> bool {
        self.window == window
            && self.surface == state.surface
            && self.scope == state.scope_generation
            && state.selected_project().is_some_and(|(id, project)| {
                id == self.project
                    && project.directory == self.directory
                    && project.layout_panes(self.layout).is_some()
            })
    }
}

pub(super) struct Shortcut {
    pub(super) window: window::Id,
    pub(super) directory: String,
    pub(super) session: Option<String>,
    pub(super) excerpt: String,
    pub(super) epoch: u64,
}

impl Shortcut {
    pub(super) fn open(self, state: &mut Workbench) -> Task<Message> {
        let Some((project, p)) = state.selected_project() else { return Task::none() };
        if p.directory != self.directory || state.dialog.is_some() {
            return Task::none();
        }
        let key = Key {
            window: self.window,
            surface: state.surface,
            project: project.into(),
            directory: self.directory,
            layout: p.active_layout,
            scope: state.scope_generation,
            source: Source::Chat(self.session),
        };
        update(state, self.window, Action::Shortcut(key, self.excerpt), true)
    }
}

#[derive(Default)]
pub(super) struct Editor {
    pub(super) draft: CollaborationDraft,
    pub(super) content: text_editor::Content,
    pub(super) catalog: Option<Result<CollaborationCatalog, Option<CollaborationError>>>,
    error: bool,
    excerpt: Option<String>,
    pub(super) run: Option<dispatch::Run>,
    pub(super) preview: Option<dispatch::Preview>,
    detail: Option<Target>,
    observer: observe::Observer,
}

pub(super) type State = HashMap<Key, Editor>;

#[derive(Clone)]
pub(crate) enum Action {
    Open(Key),
    Restore(Key, RunRef),
    Shortcut(Key, String),
    Excerpt(Id, String),
    Insert(Id),
    Submit(Id),
    Retry(Id),
    Progress(Key, Id, Option<CollaborationSnapshot>, bool),
    Graph(Id, String, u64, GraphAction),
    History(Id, bool),
    Page(Id, Id, Option<(Vec<CollaborationRun>, Option<String>)>),
    Select(Id, CollaborationRun),
    Refresh(Id),
    Read(Key, Id, Option<CollaborationSnapshot>),
    Report(Key, Id, Option<String>),
    Preview(Id),
    Confirm(Id, Id),
    Abandon(Id, Id),
    Created(Key, Id, Option<CliWorkbenchDraft>),
    Loaded(Id, Result<CollaborationCatalog, Option<CollaborationError>>),
    Edit(Id, AgentEdit),
    Choose(Id, String),
}

pub(super) fn entry(
    ui: View,
    state: &Workbench,
    project: &str,
    layout: u64,
    source: Source,
) -> Element<'static, Message> {
    let p = &state.projects[project];
    let key = Key {
        window: ui.window,
        surface: ui.surface,
        project: project.into(),
        directory: p.directory.clone(),
        layout,
        source,
        scope: state.scope_generation,
    };
    control(
        ui.label("协作"),
        (!p.disconnected && !p.directory.is_empty())
            .then(|| ui.msg(Work::Collaboration(Action::Open(key)))),
        false,
    )
    .padding([2, 6])
    .into()
}

pub(super) fn disabled(
    catalog: &CollaborationCatalog,
    agent: &CollaborationAgent,
) -> Option<CollaborationError> {
    agent.unavailable_reason.or_else(|| {
        (catalog.modes.is_empty() || !matches!(agent.runtime.as_str(), "native" | "acp"))
            .then_some(CollaborationError::InsufficientCapability)
    })
}

pub(super) fn manual(tab: &Tab) -> bool {
    matches!(
        tab.session.target,
        CliWorkbenchTarget::NativeCli { .. } | CliWorkbenchTarget::ManagedCodex { .. }
    ) && tab.session.capabilities.available
        && tab.session.capabilities.terminal
        && tab.session.capabilities.delivery == CliWorkbenchDeliveryCapability::Draft
        && tab.can_send()
        && !tab.missing
        && !tab.reply_pending()
}

pub(super) fn update(
    state: &mut Workbench,
    window: window::Id,
    action: Action,
    visible: bool,
) -> Task<Message> {
    // Responses belong to the source editor, even after dismissal or a project switch.
    if let Action::Progress(ref key, ..) | Action::Read(ref key, ..) | Action::Report(ref key, ..) =
        action
    {
        if key.window != window
            || key.scope != state.scope_generation
            || key.surface != state.surface
            || !update::current_scope(state)
        {
            return Task::none();
        }
        let Some(editor) = state.collaboration.get_mut(key) else { return Task::none() };
        match action {
            Action::Progress(_, ticket, snapshot, done) => {
                if !editor.run.as_ref().is_some_and(|r| r.ticket == ticket) {
                    return Task::none();
                }
                editor.progress(ticket, snapshot, done);
                if !done || editor.observer.selected.is_some() {
                    return Task::none();
                }
            }
            Action::Read(_, ticket, snapshot) => {
                if editor.observer.reading.as_ref() != Some(&ticket) {
                    return Task::none();
                }
                editor.received(ticket, snapshot);
            }
            Action::Report(_, ticket, report) => {
                if let Some((id, value)) = &mut editor.observer.child
                    && *id == ticket
                {
                    *value = report;
                }
                return Task::none();
            }
            _ => unreachable!(),
        }
        if matches!(&state.dialog, Some(Dialog::Collaboration(active,_)) if active == key)
            && state.selected.as_deref() == Some(key.project.as_str())
            && state
                .projects
                .get(&key.project)
                .is_some_and(|p| !p.disconnected && p.directory == key.directory)
            && matches!(editor.catalog, Some(Ok(_)))
            && !editor.observer.failed
            && editor.observer.reading.is_none()
            && editor
                .selected_view()
                .is_some_and(|v| v.snapshot().is_some() && v.terminal().is_none())
            && let Some(client) = state.client.clone()
        {
            return editor.read(key.clone(), client, None, true);
        }
        return Task::none();
    }
    if let Action::Created(key, ticket, result) = action {
        if key.window != window
            || key.scope != state.scope_generation
            || key.surface != state.surface
        {
            return Task::none();
        }
        let Some(editor) = state.collaboration.get_mut(&key) else { return Task::none() };
        let Some(preview) = editor.preview.as_mut().filter(|p| p.id == ticket && p.pending) else {
            return Task::none();
        };
        preview.pending = false;
        preview.failed = true;
        // A retry retains the gateway id, but must have a fresh confirmation.
        preview.id = Id::unique();
        let Source::Gateway(Some(session)) = &key.source else { return Task::none() };
        let Some(draft) = result.filter(|d| {
            d.id.request_id == preview.request
                && d.id.target_session_id == *session
                && d.text == preview.text
        }) else {
            return Task::none();
        };
        let Some(tab) = state
            .projects
            .get_mut(&key.project)
            .filter(|p| p.directory == key.directory)
            .and_then(|p| p.tabs.get_mut(session))
            .filter(|t| t.session.target == preview.target)
        else {
            return Task::none();
        };
        let dialog = preview.dialog.clone();
        editor.preview = None;
        let request = draft.id.request_id.clone();
        if !tab.drafts.iter().any(|d| d.id == draft.id) {
            tab.drafts.push(draft);
        }
        state.epoch += 1;
        if visible
            && key.current(state, window)
            && matches!(&state.dialog,Some(Dialog::Collaboration(active,token)) if active == &key && *token == dialog)
        {
            state.dialog = Some(Dialog::ReadDraft(
                SessionKey { project: key.project, session: session.clone() },
                request,
            ));
        }
        return Task::none();
    }
    if matches!(action, Action::Open(_) | Action::Shortcut(..) | Action::Restore(..)) {
        let (key, excerpt, restore) = match action {
            Action::Open(key) => (key, None, None),
            Action::Restore(key, run) => (key, None, Some(run)),
            Action::Shortcut(key, text) => (key, Some(text), None),
            _ => unreachable!(),
        };
        if !visible
            || (state.dialog.is_some()
                && !(restore.is_some()
                    && matches!(&state.dialog,Some(Dialog::Collaboration(active,_)) if active == &key)))
            || !key.current(state, window)
            || key.directory.is_empty()
            || state.projects[&key.project].disconnected
        {
            return Task::none();
        }
        if restore.is_none()
            && let Source::Gateway(Some(session)) = &key.source
        {
            let project = state.projects.get_mut(&key.project).unwrap();
            let Some(tab) = project.tabs.get(session) else { return Task::none() };
            if project.layout_with_tab(tab.view_id) != Some(key.layout) {
                return Task::none();
            }
            if !project.layout_panes(key.layout).is_some_and(|p| p.is_visible_tab(tab.view_id)) {
                return Task::none();
            }
            project.select(session);
        }
        let token = Id::unique();
        let editor = state.collaboration.entry(key.clone()).or_default();
        if let Some(run) = restore {
            editor.reset_selection(Some(run));
        }
        editor.catalog = None;
        editor.observer.page.clear();
        editor.observer.cursor = None;
        editor.observer.listing = None;
        editor.observer.reading = None;
        editor.observer.stopping = false;
        editor.observer.child = None;
        editor.detail = None;
        editor.observer.failed = editor.selected_view().is_some_and(|v| v.snapshot().is_some());
        editor.excerpt = None;
        if editor.preview.as_ref().is_some_and(|p| !p.pending && !p.failed) {
            editor.preview = None;
        }
        editor.error = false;
        let directory = key.directory.clone();
        let scope = key.scope;
        state.dialog = Some(Dialog::Collaboration(key.clone(), token.clone()));
        state.default_shell_pending = false;
        let focus = operation::focus(token.clone());
        let Some(client) = state.client.clone() else {
            editor.catalog = Some(Err(None));
            return focus;
        };
        // Only the project's gateway client may resolve main. Never use the tab's credential.
        let source = key.clone();
        let load = Task::run(
            iced::stream::channel(2, async move |mut out| {
                use iced::futures::SinkExt;
                let result =
                    if let Some(visible) = dispatch::authorize(&client, &source, None).await {
                        if let Some(input) = excerpt {
                            let text = if input.trim().is_empty() { visible } else { input };
                            let _ = out.send(Action::Excerpt(token.clone(), text)).await;
                        }
                        client.collaboration_agents(Some(&directory)).await.map_err(|e| match e {
                            CollaborationClientError::Business(reason) => Some(reason),
                            CollaborationClientError::Http(401 | 403) => {
                                Some(CollaborationError::Denied)
                            }
                            CollaborationClientError::Http(404 | 405) => {
                                Some(CollaborationError::InsufficientCapability)
                            }
                            _ => None,
                        })
                    } else {
                        Err(Some(CollaborationError::Denied))
                    };
                let _ = out.send(Action::Loaded(token, result)).await;
            }),
            move |action| update::response(window, scope, Work::Collaboration(action)),
        );
        return Task::batch([focus, load]);
    }
    let Some(Dialog::Collaboration(key, token)) = &state.dialog else { return Task::none() };
    if !key.current(state, window) {
        return Task::none();
    }
    let project = &state.projects[&key.project];
    let connected =
        visible && !project.disconnected && !state.legacy_projects && update::current_scope(state);
    let tab = match &key.source {
        Source::Gateway(Some(id)) => {
            project.tabs.get(id).filter(|t| project.layout_with_tab(t.view_id) == Some(key.layout))
        }
        _ => None,
    };
    let native = tab.filter(|t| connected && state.terminal_available && manual(t));
    let Some(editor) = state.collaboration.get_mut(key) else { return Task::none() };
    if editor.preview.is_some()
        && !matches!(
            action,
            Action::Loaded(..) | Action::Page(..) | Action::Confirm(..) | Action::Abandon(..)
        )
    {
        return Task::none();
    }
    match action {
        Action::Excerpt(id, excerpt) if id == *token && !excerpt.trim().is_empty() => {
            editor.excerpt = Some(excerpt);
        }
        Action::Insert(id)
            if connected && id == *token && matches!(editor.catalog, Some(Ok(_))) =>
        {
            if let Some(excerpt) = editor.excerpt.take() {
                editor.error = editor.draft.paste(&excerpt).is_err();
                sync_content(&editor.draft, &mut editor.content);
            }
        }
        Action::Submit(ref id) | Action::Retry(ref id)
            if connected
                && id == token
                && (matches!(action, Action::Retry(_))
                    || matches!(editor.catalog, Some(Ok(_)))) =>
        {
            if let Some(client) = state.client.clone() {
                return editor.start(key.clone(), client, matches!(action, Action::Retry(_)));
            }
        }
        Action::History(id, next)
            if connected && id == *token && matches!(editor.catalog, Some(Ok(_))) =>
        {
            if let Some(client) = state.client.clone() {
                return editor.list(key.clone(), id, client, next);
            }
        }
        Action::Page(id, ticket, page)
            if id == *token && editor.observer.listing.as_ref() == Some(&ticket) =>
        {
            editor.observer.listing = None;
            if let Some((runs, cursor)) = page {
                if editor.selected_view().is_none() {
                    editor.observer.failed = false;
                }
                editor.observer.page = runs;
                editor.observer.cursor = cursor;
            } else {
                editor.observer.page.clear();
                editor.observer.cursor = None;
                editor.observer.failed = true;
                editor.observer.reading = None;
                editor.observer.child = None;
            }
        }
        Action::Select(id, run)
            if connected && id == *token && editor.observer.page.contains(&run) =>
        {
            if let Some(client) = state.client.clone() {
                editor.reset_selection(Some(RunRef::from(&run)));
                return editor.read(key.clone(), client, None, false);
            }
        }
        Action::Refresh(id)
            if connected && id == *token && matches!(editor.catalog, Some(Ok(_))) =>
        {
            if let Some(client) = state.client.clone() {
                return editor.read(key.clone(), client, None, false);
            }
        }
        Action::Graph(id, parent, seq, click)
            if connected && id == *token && matches!(editor.catalog, Some(Ok(_))) =>
        {
            if let Some(client) = state.client.clone() {
                return editor.graph(key.clone(), client, &parent, seq, click);
            }
        }
        Action::Preview(id)
            if id == *token
                && editor.preview.is_none()
                && !editor.draft.body().trim().is_empty() =>
        {
            let Some(tab) = native else { return Task::none() };
            let Ok(request) = ordered_id::ascending(ordered_id::Prefix::Message, None) else {
                return Task::none();
            };
            editor.preview = Some(dispatch::Preview {
                id: Id::unique(),
                dialog: token.clone(),
                target: tab.session.target.clone(),
                text: editor.draft.body().into(),
                request,
                pending: false,
                failed: false,
            });
        }
        Action::Confirm(id, preview) if id == *token => {
            let Some(tab) = native else { return Task::none() };
            let Some(p) = editor.preview.as_mut().filter(|p| {
                p.id == preview
                    && p.target == tab.session.target
                    && p.text == editor.draft.body()
                    && !p.pending
            }) else {
                return Task::none();
            };
            if let Some(client) = state.client.clone() {
                p.dialog = token.clone();
                return p.send(key.clone(), client);
            }
        }
        Action::Abandon(id, preview)
            if visible
                && id == *token
                && editor.preview.as_ref().is_some_and(|p| p.id == preview && !p.pending) =>
        {
            editor.preview = None
        }
        Action::Loaded(id, result) if id == *token && editor.catalog.is_none() => {
            let denied = matches!(result, Err(Some(CollaborationError::Denied)));
            let authorized = result.is_ok();
            editor.catalog = Some(result);
            if authorized
                && !project.disconnected
                && let Some(client) = state.client.clone()
            {
                return editor.read(key.clone(), client, None, false);
            }
            if denied {
                editor.excerpt = None;
                editor.observer = Default::default();
                editor.run = None;
            }
        }
        Action::Edit(id, edit) if visible && id == *token => {
            editor.error = edit.apply(&mut editor.draft, &mut editor.content).is_err();
        }
        Action::Choose(id, role)
            if visible && id == *token && !state.projects[&key.project].disconnected =>
        {
            let Some(Ok(catalog)) = &editor.catalog else { return Task::none() };
            let Some(agent) =
                catalog.agents.iter().find(|a| a.key == role && disabled(catalog, a).is_none())
            else {
                return Task::none();
            };
            let selection = editor.draft.selection_chars();
            if selection.is_empty()
                && selection.start > 0
                && editor.draft.body().chars().nth(selection.start - 1) == Some('@')
            {
                let _ = editor.draft.select_chars(selection.start - 1..selection.start);
            }
            editor.error = editor.draft.insert_agent(agent).is_err();
            sync_content(&editor.draft, &mut editor.content);
            return operation::focus(id);
        }
        _ => {}
    }
    Task::none()
}

pub(super) fn restore_focus(state: &Workbench, key: &Key) -> Task<Message> {
    if let Source::Gateway(Some(session)) = &key.source
        && let Some((project, p)) = state.selected_project()
        && project == key.project
        && p.active_layout == key.layout
        && let Some(tab) = p.active_tab().filter(|tab| tab.session.id == *session)
        && !tab.session.capabilities.terminal
        && tab.can_edit_reply()
    {
        return operation::focus(tab.reply_context.editor_id());
    }
    super::terminal::focus(state)
}

fn reason(ui: View, error: CollaborationError) -> String {
    serde_json::to_value(error)
        .ok()
        .and_then(|value| desktop_i18n::input::collaboration_error(value.as_str()?))
        .and_then(|message| message.render(ui.i18n).ok())
        .unwrap_or_else(|| ui.label("不支持").into())
}

pub(super) fn view<'a>(
    app: &App,
    ui: View,
    state: &'a Workbench,
    key: &'a Key,
    token: &Id,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let close = ui.msg(Work::Dismiss);
    if !key.current(state, ui.window) || !update::current_scope(state) {
        let card = settings_modal_card(column![
            text(ui.label("请先选择协作项目")),
            control(ui.label("返回"), Some(close.clone()), false)
        ]);
        return settings_modal_overlay_with_escape(base, close, card);
    }
    let project = &state.projects[&key.project];
    let editor = &state.collaboration[key];
    let action = |a| ui.msg(Work::Collaboration(a));
    if let Some(preview) = &editor.preview {
        let enabled = !project.disconnected
            && state.terminal_available
            && !preview.pending
            && matches!(&key.source,Source::Gateway(Some(id)) if project.tabs.get(id).is_some_and(|tab|
                manual(tab) && tab.session.target == preview.target));
        let abandon = if preview.pending {
            close.clone()
        } else {
            action(Action::Abandon(token.clone(), preview.id.clone()))
        };
        let target = match &key.source {
            Source::Gateway(Some(id)) => {
                project.tabs.get(id).map(|t| super::view::tab_label(state, t))
            }
            _ => None,
        };
        let mut content = column![
            text(ui.label("待人工发送")).size(17),
            text(format!(
                "{} · {} · {}",
                project.name,
                project.directory,
                target.unwrap_or_default()
            ))
            .size(13),
            text(ui.label("待人工发送")).size(13),
            container(vertical(column![text(preview.text.as_str())])).max_height(320),
        ]
        .spacing(10);
        if preview.failed {
            content = content.push(text(ui.label("请求失败")));
        }
        let card = settings_modal_card(
            content.push(
                row![
                    control(ui.label("返回"), Some(abandon.clone()), false),
                    control(
                        format!("{} · {}", ui.label("确认"), ui.label("草稿")),
                        enabled.then(|| action(Action::Confirm(token.clone(), preview.id.clone()))),
                        true
                    ),
                ]
                .spacing(8),
            ),
        )
        .width(Length::Fill)
        .max_width(640);
        return settings_modal_overlay_with_escape(base, abandon, card);
    }
    let mut body = column![
        text(format!("{} · {}", project.name, project.directory)).size(14),
        text(format!("{} · main", ui.label("主智能体"))).size(13),
        composer::collaboration_editor(app, ui, token.clone(), &editor.content, &editor.draft),
    ]
    .spacing(8);
    if let Some(excerpt) = &editor.excerpt
        && matches!(editor.catalog, Some(Ok(_)))
    {
        body = body
            .push(text(ui.label("预览")).size(13))
            .push(text(excerpt.as_str()).size(14))
            .push(control(ui.label("插入"), Some(action(Action::Insert(token.clone()))), false));
    } else if matches!(key.source, Source::Chat(_)) && editor.draft.body().trim().is_empty() {
        body = body.push(text(reason(ui, CollaborationError::MissingContext)).size(13));
    }
    if !project.disconnected && matches!(editor.catalog, Some(Ok(_))) {
        let observer = &editor.observer;
        let mut history = row![control(
            ui.label("查看协作历史"),
            observer.listing.is_none().then(|| action(Action::History(token.clone(), false))),
            false
        )]
        .spacing(8);
        if observer.cursor.is_some() {
            history = history.push(control(
                ui.label("下一页"),
                observer.listing.is_none().then(|| action(Action::History(token.clone(), true))),
                false,
            ));
        }
        body = body.push(history);
        for item in &observer.page {
            body = body.push(control(
                format!("{} · {}", item.parent_session_id, item.run_id),
                Some(action(Action::Select(token.clone(), item.clone()))),
                false,
            ));
        }
        if observer.failed {
            body = body.push(
                text(ui.label(if observer.reading.is_some() {
                    "加载中"
                } else {
                    "请求失败"
                }))
                .size(13),
            );
            if observer.reading.is_none() && editor.identity().is_some() {
                body = body.push(control(
                    ui.label("刷新状态"),
                    Some(action(Action::Refresh(token.clone()))),
                    false,
                ));
            }
        } else if let Some(view) = editor.selected_view()
            && let Some(snapshot) = view.snapshot()
        {
            let id = token.clone();
            let seq = snapshot.run.seq;
            body = body.push(
                row![
                    text(snapshot.run.run_id.as_str()).size(13).width(Length::Fill),
                    control(
                        ui.label("刷新状态"),
                        (observer.reading.is_none() && !observer.stopping)
                            .then(|| action(Action::Refresh(token.clone()))),
                        false
                    ),
                ]
                .spacing(8),
            );
            if let Some(error) = snapshot.run.error {
                body = body.push(text(reason(ui, error)).size(13));
            }
            for node in view.current() {
                body = body.push(
                    text(format!(
                        "{} · {} · {}",
                        ui.label("当前步骤"),
                        node.agent_key,
                        node.step_id
                    ))
                    .size(13),
                );
            }
            body = body.push(
                iced::widget::responsive(move |size| {
                    let id = id.clone();
                    Graph::new(view, ui.i18n, size.width, observer.expanded, |_| Default::default())
                        .element()
                        .map(move |click| {
                            ui.msg(Work::Collaboration(Action::Graph(
                                id.clone(),
                                snapshot.run.parent_session_id.clone(),
                                seq,
                                click,
                            )))
                        })
                })
                .height(Length::Shrink),
            );
            if let Some(detail) = editor.details(view, ui) {
                body = body.push(text(detail).size(13));
            }
        } else if observer.reading.is_some() || editor.run.as_ref().is_some_and(|r| r.pending) {
            body = body.push(text(ui.label("加载中")));
        }
        if observer.selected.is_none()
            && let Some(run) = &editor.run
            && !run.pending
            && run.view.snapshot().is_none()
        {
            body = body.push(text(ui.label("请求失败")).size(13));
            if let Ok(Some(intent)) = run.body.collaboration() {
                body = body.push(text(intent.body).size(13));
            }
            body = body.push(control(
                ui.label("重试"),
                Some(action(Action::Retry(token.clone()))),
                false,
            ));
        }
    }
    if editor.error || !editor.draft.unresolved().is_empty() {
        body = body.push(text(reason(ui, CollaborationError::InvalidInput)).size(13));
    }
    if !editor.draft.mentions().is_empty() {
        body = body.push(
            text(
                editor
                    .draft
                    .mentions()
                    .iter()
                    .map(|m| format!("{} ({})", m.label, m.key))
                    .collect::<Vec<_>>()
                    .join(" · "),
            )
            .size(13),
        );
    }
    if project.disconnected {
        body = body.push(text(ui.label("工作台与网关断开连接")));
    } else {
        match &editor.catalog {
            None => body = body.push(text(ui.label("加载中"))),
            Some(Err(error)) => {
                body = body.push(text(
                    error
                        .map(|e| reason(ui, e))
                        .unwrap_or_else(|| ui.label("无法读取工作台项目").into()),
                ))
            }
            Some(Ok(catalog)) => {
                if !catalog.agents.iter().any(|a| disabled(catalog, a).is_none()) {
                    body = body.push(text(reason(ui, CollaborationError::NoCandidates)).size(13));
                }
                if editor.draft.mentions().iter().any(|m| {
                    !catalog.agents.iter().any(|a| {
                        disabled(catalog, a).is_none()
                            && a.key == m.key
                            && m.label.strip_prefix('@') == Some(a.display_name.as_str())
                    })
                }) {
                    body = body
                        .push(text(ui.label("智能体身份已变更，请刷新列表并重新点名")).size(13));
                }
                for agent in &catalog.agents {
                    let blocked = disabled(catalog, agent);
                    let label = match blocked {
                        None => ui.label("委派").to_owned(),
                        Some(CollaborationError::InsufficientCapability) => {
                            ui.label("不支持").into()
                        }
                        Some(error) => reason(ui, error),
                    };
                    let choose = blocked.is_none().then(|| {
                        ui.msg(Work::Collaboration(Action::Choose(
                            token.clone(),
                            agent.key.clone(),
                        )))
                    });
                    body = body.push(control(
                        format!("{} ({}) · {}", agent.display_name, agent.key, label),
                        choose,
                        false,
                    ));
                }
            }
        }
        if let Source::Gateway(Some(session)) = &key.source
            && let Some(tab) = project.tabs.get(session)
            && !matches!(tab.session.target, CliWorkbenchTarget::Acp { .. })
        {
            let available = manual(tab) && state.terminal_available && !state.legacy_projects;
            let status = if available {
                format!("{} · {}", ui.label("草稿"), ui.label("人工"))
            } else {
                ui.label("不支持").into()
            };
            body = body.push(
                text(format!("{} · {}", super::view::tab_label(state, tab), status)).size(13),
            );
            if available {
                body = body.push(control(
                    format!("{} · {}", ui.label("预览"), ui.label("草稿")),
                    (!editor.draft.body().trim().is_empty())
                        .then(|| action(Action::Preview(token.clone()))),
                    false,
                ));
                for draft in &tab.drafts {
                    let target =
                        SessionKey { project: key.project.clone(), session: session.clone() };
                    body = body.push(control(
                        ui.label("待人工发送"),
                        Some(ui.msg(Work::ShowDraft(target, draft.id.request_id.clone()))),
                        false,
                    ));
                }
            }
        }
    }
    let card = settings_modal_card(
        column![
            row![
                text(ui.label("协作任务")).size(17).width(Length::Fill),
                settings_close_button(close.clone())
            ]
            .align_y(Alignment::Center),
            container(vertical(body).height(Length::Shrink)).max_height(420),
            row![
                control(ui.label("返回"), Some(close.clone()), false),
                control(
                    format!("{} · {}", ui.label("发送"), ui.label("协作")),
                    (!project.disconnected
                        && !state.legacy_projects
                        && editor.new_request().is_some())
                    .then(|| action(Action::Submit(token.clone()))),
                    true
                ),
            ]
            .spacing(8),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .max_width(640);
    settings_modal_overlay_with_escape(base, close, card)
}
