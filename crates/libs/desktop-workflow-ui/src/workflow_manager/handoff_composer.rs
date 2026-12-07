use super::{StepHandoff, WorkflowManagerState};
use desktop_chat_input::input_panel::execution_model_picker as models;
use desktop_chat_tools::{
    state::{localized_tool_name, tool_group},
    tool_selector::{context_list_button_style, matches_query},
};
use desktop_i18n::I18n;
use desktop_settings_providers::state::ProviderModelsSummary;
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_checkbox_style, settings_muted_text_style,
    settings_panel_style, settings_text_editor, settings_text_input,
};
use iced::keyboard::{Key, key::Named};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{
    Id, button, checkbox, column, container, operation, row, scrollable, text, text_editor,
};
use iced::{Element, Length, Padding, Task};
use std::sync::Arc;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpSessionModelSelection,
};
use vw_api_task_lifecycle::step_workflow::StepAgentExecutionOptions;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoffTarget {
    Draft(usize),
    Project,
}

impl HandoffTarget {
    fn id(self, control: &str) -> String {
        match self {
            Self::Draft(index) => format!("workflow-handoff:{index}:{control}"),
            Self::Project => format!("project-handoff:{control}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffDirectoryScope {
    pub gateway: String,
    pub tenant: vw_api_transport::TenantScope,
    pub user: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffDirectoryRequest {
    pub generation: u64,
    pub project: Option<String>,
    pub agent: String,
    pub scope: HandoffDirectoryScope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReferenceKind {
    Tool,
    Skill,
    Mcp,
}

impl ReferenceKind {
    const ALL: [Self; 3] = [Self::Tool, Self::Skill, Self::Mcp];

    fn label(self) -> &'static str {
        match self {
            Self::Tool => "工具",
            Self::Skill => "技能",
            Self::Mcp => "MCP",
        }
    }

    fn ids(self, execution: &StepAgentExecutionOptions) -> &Option<Vec<String>> {
        match self {
            Self::Tool => &execution.tool_ids,
            Self::Skill => &execution.skill_ids,
            Self::Mcp => &execution.mcp_tool_ids,
        }
    }

    fn ids_mut(self, execution: &mut StepAgentExecutionOptions) -> &mut Option<Vec<String>> {
        match self {
            Self::Tool => &mut execution.tool_ids,
            Self::Skill => &mut execution.skill_ids,
            Self::Mcp => &mut execution.mcp_tool_ids,
        }
    }

    fn token(self, id: &str) -> String {
        let kind = match self {
            Self::Tool => "tool",
            Self::Skill => "skill",
            Self::Mcp => "mcp",
        };
        format!("[[{kind}:{}]]", id.replace('%', "%25").replace(']', "%5D"))
    }
}

#[derive(Debug, Clone)]
pub struct HandoffReference {
    pub kind: ReferenceKind,
    pub id: String,
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub enum HandoffModelAgent {
    Native { default_model: Option<String> },
    Acp { backend: String, sources: Option<Vec<AcpModelSourceCapability>> },
}

#[derive(Debug, Clone)]
pub struct HandoffDirectory {
    pub references: Vec<HandoffReference>,
    pub unavailable: Vec<ReferenceKind>,
    pub models: Option<Vec<ProviderModelsSummary>>,
    pub agent: HandoffModelAgent,
}

impl HandoffDirectory {
    fn model_context(&self) -> models::Context<'_> {
        let agent = match &self.agent {
            HandoffModelAgent::Native { default_model } => {
                models::Agent::ShiJu { default_model: default_model.as_deref() }
            }
            HandoffModelAgent::Acp { backend, sources } => {
                models::Agent::Acp { backend, sources: sources.as_deref(), native_efforts: None }
            }
        };
        models::Context {
            agent,
            catalog: self
                .models
                .as_deref()
                .map_or(models::Catalog::Unavailable, models::Catalog::Ready),
        }
    }
}

#[derive(Debug, Clone)]
pub enum HandoffComposerAction {
    Edit(text_editor::Action),
    Workflow(bool),
    OpenContext,
    CloseContext,
    Search(String),
    ReferenceKind(ReferenceKind),
    Navigate(bool),
    Choose,
    Toggle(ReferenceKind, String),
    Model(models::Action),
    ResetModel,
    RefreshDirectory,
}

#[derive(Debug, Clone)]
pub(super) struct HandoffComposer {
    editor: text_editor::Content,
    model: models::Picker,
    context_open: bool,
    query: String,
    kind: ReferenceKind,
    highlighted: usize,
    request: Option<HandoffDirectoryRequest>,
    directory: Option<Result<HandoffDirectory, String>>,
}

impl HandoffComposer {
    pub(super) fn new(handoff: &StepHandoff) -> Option<Self> {
        let StepHandoff::Agent { instructions, execution, .. } = handoff else { return None };
        Some(Self {
            editor: text_editor::Content::with_text(instructions),
            model: model_from_options(execution.as_ref()),
            context_open: false,
            query: String::new(),
            kind: ReferenceKind::Tool,
            highlighted: 0,
            request: None,
            directory: None,
        })
    }

    fn begin_directory(
        &mut self,
        generation: &mut u64,
        project: Option<&str>,
        scope: &HandoffDirectoryScope,
        agent: &str,
    ) -> Option<HandoffDirectoryRequest> {
        if agent.is_empty()
            || self.request.as_ref().is_some_and(|request| {
                &request.scope == scope
                    && request.project.as_deref() == project
                    && request.agent == agent
            })
        {
            return None;
        }
        *generation = generation.wrapping_add(1);
        let request = HandoffDirectoryRequest {
            generation: *generation,
            scope: scope.clone(),
            project: project.map(str::to_owned),
            agent: agent.to_owned(),
        };
        self.request = Some(request.clone());
        self.directory = None;
        self.model.open = false;
        self.highlighted = 0;
        Some(request)
    }

    fn directory(&self) -> Option<&HandoffDirectory> {
        self.directory.as_ref()?.as_ref().ok()
    }

    fn visible_references(&self, i18n: I18n) -> Vec<(&HandoffReference, String)> {
        let mut references = self
            .directory()
            .into_iter()
            .flat_map(|directory| &directory.references)
            .filter(|reference| reference.kind == self.kind)
            .filter_map(|reference| {
                let label = if reference.kind == ReferenceKind::Tool {
                    localized_tool_name(i18n, &reference.id)
                } else {
                    reference.label.clone()
                };
                matches_query(&self.query, &[&reference.id, &label, &reference.description])
                    .then_some((reference, label))
            })
            .collect::<Vec<_>>();
        references.sort_by(|(left, left_label), (right, right_label)| {
            let group = |reference: &HandoffReference| {
                (reference.kind == ReferenceKind::Tool).then(|| tool_group(&reference.id))
            };
            (group(left), left_label, &left.id).cmp(&(group(right), right_label, &right.id))
        });
        references
    }

    pub(super) fn update<Message: 'static>(
        &mut self,
        handoff: &mut StepHandoff,
        target: HandoffTarget,
        action: HandoffComposerAction,
        i18n: I18n,
    ) -> Task<Message> {
        let StepHandoff::Agent { instructions, execution, .. } = handoff else {
            return Task::none();
        };
        match action {
            HandoffComposerAction::Edit(action) => {
                let editing = action.is_edit();
                self.editor.perform(action);
                if editing {
                    let updated = self.editor.text();
                    if let Some(execution) = execution {
                        for kind in ReferenceKind::ALL {
                            if let Some(ids) = kind.ids_mut(execution) {
                                ids.retain(|id| {
                                    let token = kind.token(id);
                                    !instructions.contains(&token) || updated.contains(&token)
                                });
                            }
                        }
                    }
                    *instructions = updated;
                }
            }
            HandoffComposerAction::Workflow(enabled) => {
                execution.get_or_insert_with(Default::default).workflow_enabled = enabled;
            }
            HandoffComposerAction::OpenContext => {
                self.context_open = true;
                self.query.clear();
                self.highlighted = 0;
                return operation::focus(Id::from(target.id("search")));
            }
            HandoffComposerAction::CloseContext => {
                self.context_open = false;
                return operation::focus(Id::from(target.id("instructions")));
            }
            HandoffComposerAction::Search(query) => {
                self.query = query;
                self.highlighted = 0;
                return self.scroll_to_reference(target, i18n);
            }
            HandoffComposerAction::ReferenceKind(kind) => {
                self.kind = kind;
                self.highlighted = 0;
                return Task::batch([
                    operation::focus(Id::from(target.id("search"))),
                    self.scroll_to_reference(target, i18n),
                ]);
            }
            HandoffComposerAction::Navigate(down) => {
                let count = self.visible_references(i18n).len();
                if count > 0 {
                    self.highlighted = if down {
                        (self.highlighted + 1) % count
                    } else {
                        (self.highlighted + count - 1) % count
                    };
                    return self.scroll_to_reference(target, i18n);
                }
            }
            HandoffComposerAction::Choose => {
                if let Some((reference, _)) = self.visible_references(i18n).get(self.highlighted) {
                    let (kind, id) = (reference.kind, reference.id.clone());
                    self.toggle_reference(instructions, execution, kind, id);
                }
            }
            HandoffComposerAction::Toggle(kind, id) => {
                self.toggle_reference(instructions, execution, kind, id);
            }
            HandoffComposerAction::Model(action) => {
                if let Some(Ok(directory)) = &self.directory {
                    let context = directory.model_context();
                    let opens_or_closes =
                        matches!(action, models::Action::Open | models::Action::Close);
                    let closing = action == models::Action::Close;
                    let task = self.model.update(context, &target.id("model"), action);
                    if closing {
                        self.model = model_from_options(execution.as_ref());
                    }
                    if !opens_or_closes && self.model.can_submit(context) {
                        let execution = execution.get_or_insert_with(Default::default);
                        execution.acp_model_source = self.model.model.as_ref().and_then(|model| {
                            matches!(context.agent, models::Agent::Acp { .. })
                                .then_some(model.source)
                        });
                        execution.model =
                            self.model.model.as_ref().and_then(|model| model.model.clone());
                        execution.reasoning_effort = self.model.reasoning_effort;
                    }
                    return task;
                }
            }
            HandoffComposerAction::ResetModel => {
                if let Some(options) = execution {
                    options.acp_model_source = None;
                    options.model = None;
                    options.reasoning_effort = None;
                }
                self.model = models::Picker::default();
            }
            HandoffComposerAction::RefreshDirectory => {
                self.request = None;
                self.directory = None;
            }
        }
        Task::none()
    }

    fn scroll_to_reference<Message>(&self, target: HandoffTarget, i18n: I18n) -> Task<Message> {
        let references = self.visible_references(i18n);
        let offset = self.highlighted as f32 / references.len().saturating_sub(1).max(1) as f32;
        operation::snap_to(
            Id::from(target.id("references")),
            scrollable::RelativeOffset { x: 0.0, y: offset },
        )
    }

    fn toggle_reference(
        &mut self,
        instructions: &mut String,
        execution: &mut Option<StepAgentExecutionOptions>,
        kind: ReferenceKind,
        id: String,
    ) {
        let token = kind.token(&id);
        let selected = execution
            .as_ref()
            .and_then(|execution| kind.ids(execution).as_ref())
            .is_some_and(|ids| ids.contains(&id));
        if selected {
            let ids = kind.ids_mut(execution.as_mut().expect("selected reference has options"));
            ids.as_mut().expect("selected reference has IDs").retain(|value| value != &id);
            let replacement = instructions
                .split_inclusive('\n')
                .filter(|line| line.trim() != token)
                .collect::<String>()
                .replace(&token, "");
            *instructions = replacement;
            self.editor = text_editor::Content::with_text(instructions);
        } else if self.directory().is_some_and(|directory| {
            directory
                .references
                .iter()
                .any(|reference| reference.kind == kind && reference.id == id)
        }) {
            if !instructions.contains(&token) {
                self.editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
                let separator =
                    if instructions.is_empty() || instructions.ends_with('\n') { "" } else { "\n" };
                self.editor.perform(text_editor::Action::Edit(text_editor::Edit::Paste(Arc::new(
                    format!("{separator}{token}"),
                ))));
                *instructions = self.editor.text();
            }
            kind.ids_mut(execution.get_or_insert_with(Default::default))
                .get_or_insert_with(Vec::new)
                .push(id);
        }
    }
}

fn model_from_options(execution: Option<&StepAgentExecutionOptions>) -> models::Picker {
    let Some(execution) = execution else { return models::Picker::default() };
    let selection = execution
        .acp_model_source
        .or_else(|| execution.model.as_ref().map(|_| AcpModelSource::SessionModel))
        .map(|source| AcpSessionModelSelection {
            source,
            provider_id: execution
                .model
                .as_deref()
                .and_then(|model| model.split_once('/'))
                .map(|(provider, _)| provider.to_owned()),
            model: execution.model.clone(),
        });
    models::Picker::new(selection, execution.reasoning_effort)
}

pub(super) fn set_handoff(
    current: &mut StepHandoff,
    composer: &mut Option<HandoffComposer>,
    mut updated: StepHandoff,
) {
    match (&*current, &mut updated) {
        (
            StepHandoff::Agent { agent_id: old_agent, instructions: old_text, .. },
            StepHandoff::Agent { agent_id, instructions, execution, .. },
        ) => {
            if old_agent != agent_id {
                if let Some(execution) = execution {
                    execution.model = None;
                    execution.acp_model_source = None;
                    execution.reasoning_effort = None;
                }
                *composer = HandoffComposer::new(&updated);
            } else if old_text != instructions || composer.is_none() {
                *composer = HandoffComposer::new(&updated);
            }
        }
        _ => *composer = HandoffComposer::new(&updated),
    }
    *current = updated;
}

fn action_button<'a>(
    label: impl Into<String>,
    action: HandoffComposerAction,
) -> iced::widget::Button<'a, HandoffComposerAction> {
    button(text(label.into()).size(13).wrapping(text::Wrapping::WordOrGlyph))
        .padding([5, 9])
        .style(rounded_action_btn_style)
        .on_press(action)
}

pub(super) fn view<'a>(
    i18n: I18n,
    target: HandoffTarget,
    handoff: &'a StepHandoff,
    composer: Option<&'a HandoffComposer>,
) -> Element<'a, HandoffComposerAction> {
    let mut fields = column![text(i18n.__("工作说明")).size(13)].spacing(7).width(Length::Fill);
    let (StepHandoff::Agent { execution, agent_id, .. }, Some(composer)) = (handoff, composer)
    else {
        return fields.into();
    };
    let popup = context_popup(i18n, target, execution.as_ref(), composer);
    let context = Element::new(
        BelowOverlay::new(
            action_button(i18n.__("添加引用"), HandoffComposerAction::OpenContext),
            popup,
        )
        .show(composer.context_open)
        .gap(5.0)
        .within_window()
        .on_close(HandoffComposerAction::CloseContext)
        .dismiss_on_escape()
        .capture_keyboard()
        .on_key_press(|key| match key {
            Key::Named(Named::ArrowDown) => Some(HandoffComposerAction::Navigate(true)),
            Key::Named(Named::ArrowUp) => Some(HandoffComposerAction::Navigate(false)),
            Key::Named(Named::Enter) => Some(HandoffComposerAction::Choose),
            _ => None,
        }),
    );
    let editor = settings_text_editor(&composer.editor)
        .id(Id::from(target.id("instructions")))
        .height(115)
        .placeholder(i18n.__("说明本步骤需要完成的工作"))
        .on_action(HandoffComposerAction::Edit);
    let mut toolbar = row![context].spacing(7);
    if let Some(directory) = composer.directory() {
        toolbar = toolbar.push(
            composer
                .model
                .view(directory.model_context(), i18n, &target.id("model"))
                .map(HandoffComposerAction::Model),
        );
        if directory.models.is_none()
            || matches!(&directory.agent, HandoffModelAgent::Acp { sources: None, .. })
        {
            toolbar = toolbar
                .push(action_button(i18n.__("重试"), HandoffComposerAction::RefreshDirectory));
        }
    } else if !agent_id.is_empty() {
        if composer.directory.as_ref().is_some_and(Result::is_err) {
            toolbar = toolbar
                .push(action_button(i18n.__("重试"), HandoffComposerAction::RefreshDirectory));
        } else {
            toolbar = toolbar.push(text(i18n.__("加载中…")).size(12));
        }
    }
    if execution.as_ref().is_some_and(|options| {
        options.acp_model_source.is_some()
            || options.model.is_some()
            || options.reasoning_effort.is_some()
    }) {
        toolbar = toolbar
            .push(action_button(i18n.__("恢复默认模型设置"), HandoffComposerAction::ResetModel));
    }
    let mut chips = row![].spacing(5);
    if let Some(execution) = execution {
        for kind in ReferenceKind::ALL {
            for id in kind.ids(execution).iter().flatten() {
                let directory = composer.directory();
                let reference = directory.and_then(|directory| {
                    directory
                        .references
                        .iter()
                        .find(|reference| reference.kind == kind && reference.id == *id)
                });
                let name = reference.map_or(id.as_str(), |reference| reference.label.as_str());
                let verification = if reference.is_some() {
                    None
                } else if directory.is_none_or(|directory| directory.unavailable.contains(&kind)) {
                    Some(i18n.__("未验证"))
                } else {
                    Some(i18n.__("不可用"))
                };
                let label = match verification {
                    Some(status) => format!("{} · {status} · {name} ×", i18n.__(kind.label())),
                    None => format!("{} · {name} ×", i18n.__(kind.label())),
                };
                chips = chips
                    .push(action_button(label, HandoffComposerAction::Toggle(kind, id.clone())));
            }
        }
    }
    fields = fields.push(
        container(column![editor, toolbar.wrap(), chips.wrap()].spacing(6))
            .padding(7)
            .width(Length::Fill)
            .style(settings_panel_style),
    );
    fields
        .push(
            checkbox(execution.as_ref().is_some_and(|options| options.workflow_enabled))
                .label(i18n.__("启用工作流"))
                .style(settings_checkbox_style)
                .text_size(13)
                .on_toggle(HandoffComposerAction::Workflow),
        )
        .into()
}

fn context_popup<'a>(
    i18n: I18n,
    target: HandoffTarget,
    execution: Option<&StepAgentExecutionOptions>,
    composer: &HandoffComposer,
) -> Element<'a, HandoffComposerAction> {
    let tabs = row(ReferenceKind::ALL.into_iter().map(|kind| {
        let selected = composer.kind == kind;
        button(text(i18n.__(kind.label())).size(13))
            .padding([5, 9])
            .style(move |theme, status| context_list_button_style(theme, status, selected))
            .on_press(HandoffComposerAction::ReferenceKind(kind))
            .into()
    }))
    .spacing(4);
    let search = settings_text_input(i18n.__("搜索当前列表"), &composer.query)
        .id(Id::from(target.id("search")))
        .on_input(HandoffComposerAction::Search);
    let mut results = column![].spacing(4);
    let mut previous_group = None;
    let visible = composer.visible_references(i18n);
    let has_results = !visible.is_empty();
    for (index, (reference, label)) in visible.into_iter().enumerate() {
        if reference.kind == ReferenceKind::Tool {
            let group = tool_group(&reference.id);
            if previous_group != Some(group) {
                previous_group = Some(group);
                results = results
                    .push(text(i18n.__(group.label())).size(12).style(settings_muted_text_style));
            }
        }
        let checked = execution
            .and_then(|execution| reference.kind.ids(execution).as_ref())
            .is_some_and(|ids| ids.contains(&reference.id));
        let highlighted = index == composer.highlighted;
        results = results.push(
            button(
                row![
                    text(label).width(Length::Fill).wrapping(text::Wrapping::WordOrGlyph),
                    text(if checked { "✓" } else { "" }),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding([5, 8])
            .style(move |theme, status| {
                context_list_button_style(theme, status, highlighted || checked)
            })
            .on_press(HandoffComposerAction::Toggle(reference.kind, reference.id.clone())),
        );
    }
    let mut panel = column![tabs, search].spacing(7);
    if composer.request.as_ref().is_some_and(|request| request.project.is_none()) {
        panel = panel.push(
            text(i18n.__("项目专属引用需在项目交接中选择。"))
                .size(12)
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(settings_muted_text_style),
        );
    }
    let unavailable = match &composer.directory {
        Some(Ok(directory)) => directory.unavailable.contains(&composer.kind),
        Some(Err(_)) => true,
        None => false,
    };
    let project_mcp = composer.kind == ReferenceKind::Mcp
        && composer.request.as_ref().is_some_and(|request| request.project.is_none());
    if unavailable && !project_mcp {
        panel = panel.push(action_button(i18n.__("重试"), HandoffComposerAction::RefreshDirectory));
    } else if composer.directory.is_none() && composer.request.is_some() {
        panel = panel.push(text(i18n.__("加载中…")).size(12));
    } else if !has_results {
        panel = panel.push(text(i18n.__("没有可选引用")).size(12));
    } else {
        panel = panel.push(
            container(
                scrollable(container(results).padding(Padding::ZERO.right(7)))
                    .id(Id::from(target.id("references")))
                    .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4))),
            )
            .max_height(190),
        );
    }
    container(panel)
        .width(Length::Fill)
        .max_width(330)
        .padding(10)
        .style(settings_panel_style)
        .into()
}

impl HandoffComposer {
    fn invalidate_directory(&mut self) {
        self.request = None;
        self.directory = None;
        self.context_open = false;
        self.model.open = false;
    }
}

fn step_agent(handoff: &StepHandoff) -> Option<&str> {
    match handoff {
        StepHandoff::Agent { agent_id, .. } => Some(agent_id),
        _ => None,
    }
}

impl WorkflowManagerState {
    pub fn handoff_editor_project(&self) -> Option<&str> {
        let drawer = self.project_drawer.as_ref()?;
        drawer.step.as_ref().map(|_| drawer.path.as_str())
    }

    pub fn begin_handoff_directories(
        &mut self,
        scope: &HandoffDirectoryScope,
        visible_project: Option<&str>,
    ) -> Vec<HandoffDirectoryRequest> {
        let mut requests = Vec::new();
        let generation = &mut self.handoff_directory_generation;
        if let Some(draft) = &mut self.draft {
            for (index, status) in draft.statuses.iter_mut().enumerate() {
                if let (Some(composer), Some(agent)) =
                    (&mut status.composer, step_agent(&status.handoff))
                {
                    if draft.focused_status.map_or(status.in_workflow, |focused| focused == index) {
                        requests.extend(composer.begin_directory(generation, None, scope, agent));
                    } else {
                        composer.invalidate_directory();
                    }
                }
            }
        }
        if let Some(drawer) = &mut self.project_drawer
            && let Some(step) = &mut drawer.step
            && let (Some(composer), Some(agent)) = (&mut step.composer, step_agent(&step.handoff))
        {
            if visible_project == Some(drawer.path.as_str()) {
                requests.extend(composer.begin_directory(
                    generation,
                    visible_project,
                    scope,
                    agent,
                ));
            } else {
                composer.invalidate_directory();
            }
        }
        requests
    }

    pub fn finish_handoff_directory(
        &mut self,
        scope: &HandoffDirectoryScope,
        visible_project: Option<&str>,
        request: &HandoffDirectoryRequest,
        result: Result<HandoffDirectory, String>,
    ) -> bool {
        if request.scope != *scope {
            return false;
        }
        let composer = if let Some(path) = request.project.as_deref() {
            self.project_drawer
                .as_mut()
                .filter(|drawer| Some(path) == visible_project && drawer.path == path)
                .and_then(|drawer| drawer.step.as_mut())
                .and_then(|step| step.composer.as_mut())
                .filter(|composer| composer.request.as_ref() == Some(request))
        } else {
            self.draft.as_mut().and_then(|draft| {
                draft.statuses.iter_mut().enumerate().find_map(|(index, status)| {
                    if !draft.focused_status.map_or(status.in_workflow, |focused| focused == index)
                    {
                        return None;
                    }
                    status
                        .composer
                        .as_mut()
                        .filter(|composer| composer.request.as_ref() == Some(request))
                })
            })
        };
        let Some(composer) = composer else { return false };
        if composer.directory.is_some() {
            return false;
        }
        composer.directory = Some(result);
        true
    }

    pub fn update_handoff_composer(
        &mut self,
        target: HandoffTarget,
        action: HandoffComposerAction,
        i18n: I18n,
    ) -> Task<super::Message> {
        let fields = match target {
            HandoffTarget::Draft(index) if !self.lifecycles_loading => {
                self.draft.as_mut().and_then(|draft| {
                    let step = draft.statuses.get_mut(index)?;
                    draft
                        .focused_status
                        .map_or(step.in_workflow, |focused| focused == index)
                        .then_some((&mut step.handoff, step.composer.as_mut()?))
                })
            }
            HandoffTarget::Project => self.project_drawer.as_mut().and_then(|drawer| {
                self.project_workflow
                    .as_ref()
                    .filter(|project| project.path == drawer.path && !project.busy)?;
                let step = drawer.step.as_mut()?;
                Some((&mut step.handoff, step.composer.as_mut()?))
            }),
            _ => None,
        };
        let Some((handoff, composer)) = fields else { return Task::none() };
        composer.update(handoff, target, action, i18n)
    }
}
