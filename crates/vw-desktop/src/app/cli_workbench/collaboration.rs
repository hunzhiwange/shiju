use super::{
    App, CliWorkbenchDeliveryCapability, CliWorkbenchTarget, Dialog, Message, SessionKey, Surface,
    Tab, Workbench, composer,
    update::{self, Action as Work},
    view::{View, control},
};
use crate::app::components::workbench_sidebar::vertical;
use desktop_chat_input::input_panel::input_editor::{AgentEdit, agent_tags::sync_content};
use desktop_ui_controls::system_settings_common::{
    settings_close_button, settings_modal_card, settings_modal_overlay_with_escape,
};
use iced::{
    Alignment, Element, Length, Task,
    widget::{Id, column, container, operation, row, text, text_editor},
    window,
};
use session_ui_types::CollaborationDraft;
use std::collections::HashMap;
use vw_api_session::{CollaborationAgent, CollaborationCatalog, CollaborationError};
use vw_gateway_client::CollaborationClientError;

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum Source {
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
    fn current(&self, state: &Workbench, window: window::Id) -> bool {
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

#[derive(Default)]
pub(super) struct Editor {
    pub(super) draft: CollaborationDraft,
    pub(super) content: text_editor::Content,
    pub(super) catalog: Option<Result<CollaborationCatalog, Option<CollaborationError>>>,
    error: bool,
}

pub(super) type State = HashMap<Key, Editor>;

#[derive(Clone)]
pub(crate) enum Action {
    Open(Key),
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
    if let Action::Open(key) = action {
        if !visible
            || state.dialog.is_some()
            || !key.current(state, window)
            || key.directory.is_empty()
            || state.projects[&key.project].disconnected
        {
            return Task::none();
        }
        if let Source::Gateway(Some(session)) = &key.source {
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
        editor.catalog = None;
        editor.error = false;
        let directory = key.directory.clone();
        let scope = key.scope;
        state.dialog = Some(Dialog::Collaboration(key, token.clone()));
        state.default_shell_pending = false;
        let focus = operation::focus(token.clone());
        let Some(client) = state.client.clone() else {
            editor.catalog = Some(Err(None));
            return focus;
        };
        // Only the project's gateway client may resolve main. Never use the tab's credential.
        let load = Task::perform(
            async move {
                client.collaboration_agents(Some(&directory)).await.map_err(|e| match e {
                    CollaborationClientError::Business(reason) => Some(reason),
                    CollaborationClientError::Http(404 | 405) => {
                        Some(CollaborationError::InsufficientCapability)
                    }
                    _ => None,
                })
            },
            move |result| {
                update::response(
                    window,
                    scope,
                    Work::Collaboration(Action::Loaded(token.clone(), result)),
                )
            },
        );
        return Task::batch([focus, load]);
    }
    let Some(Dialog::Collaboration(key, token)) = &state.dialog else { return Task::none() };
    if !key.current(state, window) {
        return Task::none();
    }
    let Some(editor) = state.collaboration.get_mut(key) else { return Task::none() };
    match action {
        Action::Loaded(id, result) if id == *token && editor.catalog.is_none() => {
            editor.catalog = Some(result);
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
    let mut body = column![
        text(format!("{} · {}", project.name, project.directory)).size(14),
        text(format!("{} · main", ui.label("主智能体"))).size(13),
        composer::collaboration_editor(app, ui, token.clone(), &editor.content, &editor.draft),
    ]
    .spacing(8);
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
            let available = manual(tab) && state.terminal_available;
            let status = if available {
                format!("{} · {}", ui.label("草稿"), ui.label("人工"))
            } else {
                ui.label("不支持").into()
            };
            body = body.push(
                text(format!("{} · {}", super::view::tab_label(state, tab), status)).size(13),
            );
            if available {
                for draft in &tab.drafts {
                    let target =
                        SessionKey { project: key.project.clone(), session: session.clone() };
                    body = body.push(control(
                        ui.label("待提交草稿"),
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
            control(ui.label("返回"), Some(close.clone()), false),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .max_width(640);
    settings_modal_overlay_with_escape(base, close, card)
}
