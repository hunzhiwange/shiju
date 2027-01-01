use super::{HandoffIdentity, Message, StepHandoff, WorkflowManagerMessage, WorkflowManagerState};
use desktop_chat_input::input_panel::{
    agent_models::Agents,
    attachment::{reference_trigger, selection_menu},
    composer::{Composer, ComposerAppearance, ComposerEditor, Picker, Toolbar, focusable_trigger},
    execution_model_picker as models,
    panel::{selected_context_card, selected_context_summary, session_tool_tab_picker},
    send_controls::workflow_toggle,
};
use desktop_chat_tools::{
    state::{SessionToolSelectorTab, localized_tool_name, tool_group},
    tool_selector::{
        AgentChoice, agent_list, agent_picker_panel, matches_query, picker_panel, picker_search,
        selector_list, skill_option, tool_option,
    },
};
use desktop_i18n::I18n;
use desktop_settings_providers::state::ProviderModelsSummary;
use desktop_ui_controls::composer_icons::ComposerIcon;
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_muted_text_style,
};
use iced::keyboard::{Key, key::Named};
use iced::widget::{
    Id, button, column, container, operation, row, scrollable, text, text_editor,
};
use iced::{Element, Length, Task};
use std::borrow::Cow;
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
    pub(super) fn id(self, control: &str) -> String {
        match self {
            Self::Draft(index) => format!("workflow-handoff:{index}:{control}"),
            Self::Project => format!("project-handoff:{control}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffDirectoryScope {
    pub window: Option<iced::window::Id>,
    pub account_generation: u64,
    pub template_directory: Option<String>,
    pub gateway: String,
    pub tenant: vw_api_transport::TenantScope,
    pub user: vw_api_transport::id::UserId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffDirectoryRequest {
    pub generation: u64,
    pub workflow: String,
    pub step: String,
    pub version: u64,
    pub project: Option<String>,
    pub agent: String,
    pub scope: HandoffDirectoryScope,
}

impl HandoffDirectoryRequest {
    pub fn native_scope(&self, backend: &str) -> models::NativeScope {
        models::NativeScope {
            window: self.scope.window,
            account_generation: self.scope.account_generation,
            form: format!("workflow:{}:{}:{}", self.workflow, self.version, self.generation),
            step: Some(self.step.clone()),
            project: None,
            directory: self.project.clone().or_else(|| self.scope.template_directory.clone()),
            agent: self.agent.clone(),
            backend: backend.to_owned(),
            session: None,
            gateway: self.scope.gateway.clone(),
            tenant: self.scope.tenant.clone(),
            user: self.scope.user.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReferenceKind {
    Tool,
    Skill,
    Mcp,
}

impl ReferenceKind {
    const ALL: [Self; 3] = [Self::Tool, Self::Skill, Self::Mcp];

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
                models::Agent::Acp { backend, sources: sources.as_deref() }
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

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum PickerKind {
    Agent,
    Reference(ReferenceKind),
}

impl PickerKind {
    const CATEGORIES: [(Self, ComposerIcon, &'static str); 4] = [
        (Self::Agent, ComposerIcon::Agent, "智能体"),
        (Self::Reference(ReferenceKind::Tool), ComposerIcon::Tools, "工具"),
        (Self::Reference(ReferenceKind::Skill), ComposerIcon::Skill, "技能"),
        (Self::Reference(ReferenceKind::Mcp), ComposerIcon::Connector, "MCP"),
    ];

    fn placeholder(self) -> &'static str {
        match self {
            Self::Agent => "搜索智能体",
            Self::Reference(ReferenceKind::Tool) => "搜索工具",
            Self::Reference(ReferenceKind::Skill) => "搜索技能",
            Self::Reference(ReferenceKind::Mcp) => "搜索当前列表",
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum PickerMenu {
    Categories(Option<PickerKind>),
    Direct(PickerKind),
}

impl PickerMenu {
    fn kind(self) -> Option<PickerKind> {
        match self {
            Self::Categories(kind) => kind,
            Self::Direct(kind) => Some(kind),
        }
    }
}

#[derive(Debug, Clone)]
pub enum HandoffComposerAction {
    Edit(text_editor::Action),
    Workflow(bool),
    OpenContext,
    OpenPicker(PickerKind),
    SelectCategory(PickerKind),
    SelectAgent(String),
    ReturnToCategories,
    CloseContext,
    Search(String),
    Navigate(bool),
    Choose,
    Toggle(ReferenceKind, String),
    ClearReferences,
    Model(models::Action),
    NativeLoaded(models::NativeReply),
    RefreshDirectory,
}

#[derive(Debug, Clone)]
pub(super) struct HandoffComposer {
    editor: text_editor::Content,
    model: models::Picker,
    menu: Option<PickerMenu>,
    query: String,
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
            menu: None,
            query: String::new(),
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
        handoff: &StepHandoff,
        workflow: &str,
        step: &str,
        version: u64,
    ) -> Option<HandoffDirectoryRequest> {
        let (agent, execution) = step_agent(handoff)?;
        if agent.is_empty()
            || self.request.as_ref().is_some_and(|request| {
                &request.scope == scope
                    && request.project.as_deref() == project
                    && request.workflow == workflow
                    && request.step == step
                    && request.version == version
                    && request.agent == agent
            })
        {
            return None;
        }
        *generation = generation.wrapping_add(1);
        let request = HandoffDirectoryRequest {
            generation: *generation,
            workflow: workflow.into(),
            step: step.into(),
            version,
            scope: scope.clone(),
            project: project.map(str::to_owned),
            agent: agent.to_owned(),
        };
        self.model.restore_selection(model_from_options(execution));
        self.request = Some(request.clone());
        self.directory = None;
        self.model.open = false;
        self.highlighted = 0;
        Some(request)
    }

    fn directory(&self) -> Option<&HandoffDirectory> {
        self.directory.as_ref()?.as_ref().ok()
    }

    fn visible_references(
        &self,
        i18n: I18n,
        execution: Option<&StepAgentExecutionOptions>,
    ) -> Vec<(Cow<'_, HandoffReference>, String)> {
        let Some(PickerKind::Reference(kind)) = self.menu.and_then(PickerMenu::kind) else {
            return Vec::new();
        };
        let available = self
            .directory()
            .into_iter()
            .flat_map(|directory| &directory.references)
            .filter(|reference| reference.kind == kind);
        let saved = execution
            .and_then(|execution| kind.ids(execution).as_deref())
            .unwrap_or_default()
            .iter()
            .filter(|id| !available.clone().any(|reference| reference.id == id.as_str()))
            .map(|id| {
                Cow::Owned(HandoffReference {
                    kind,
                    id: id.clone(),
                    label: self.reference_label(i18n, kind, id),
                    description: String::new(),
                })
            });
        let mut references = available
            .clone()
            .map(Cow::Borrowed)
            .chain(saved)
            .filter_map(|reference| {
                let label = if kind == ReferenceKind::Tool && matches!(reference, Cow::Borrowed(_))
                {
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
            (group(left.as_ref()), left_label, &left.id).cmp(&(
                group(right.as_ref()),
                right_label,
                &right.id,
            ))
        });
        references
    }

    fn visible_agents<'a>(&self, identities: &'a [HandoffIdentity]) -> Vec<&'a HandoffIdentity> {
        identities
            .iter()
            .filter(|identity| {
                identity.is_agent
                    && matches_query(
                        &self.query,
                        &[&identity.id, &identity.label, &identity.presentation.subtitle],
                    )
            })
            .collect()
    }

    pub(super) fn update<Message: iced::advanced::graphics::futures::MaybeSend + 'static>(
        &mut self,
        handoff: &mut StepHandoff,
        target: HandoffTarget,
        action: HandoffComposerAction,
        i18n: I18n,
        identities: &[HandoffIdentity],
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
            HandoffComposerAction::OpenContext | HandoffComposerAction::ReturnToCategories => {
                self.menu = Some(PickerMenu::Categories(None));
                self.query.clear();
                self.highlighted = 0;
            }
            HandoffComposerAction::OpenPicker(kind) => {
                self.menu = Some(PickerMenu::Direct(kind));
                self.query.clear();
                self.highlighted = 0;
                return operation::focus(if kind == PickerKind::Agent {
                    models::control_id(&target.id("model"), "agent-search")
                } else {
                    Id::from(target.id("search"))
                });
            }
            HandoffComposerAction::SelectCategory(kind) => {
                let menu = Some(PickerMenu::Categories(Some(kind)));
                if self.menu != menu {
                    self.menu = menu;
                    self.query.clear();
                    self.highlighted = 0;
                    return operation::focus(Id::from(target.id("search")));
                }
            }
            HandoffComposerAction::CloseContext => {
                if self.model.open {
                    self.dismiss_model(execution.as_ref());
                }
                self.menu = None;
                return operation::focus(Id::from(target.id("instructions")));
            }
            HandoffComposerAction::Search(query) => {
                self.query = query;
                self.highlighted = 0;
                if self.model.open {
                    return operation::snap_to(
                        models::control_id(&target.id("model"), "agents"),
                        scrollable::RelativeOffset::START,
                    );
                }
                return operation::snap_to(
                    Id::from(target.id("references")),
                    scrollable::RelativeOffset::START,
                );
            }
            HandoffComposerAction::Navigate(down) => {
                let count = match self.menu.and_then(PickerMenu::kind) {
                    Some(PickerKind::Agent) => self.visible_agents(identities).len(),
                    Some(PickerKind::Reference(_)) => {
                        self.visible_references(i18n, execution.as_ref()).len()
                    }
                    None => PickerKind::CATEGORIES.len(),
                };
                if count > 0 {
                    self.highlighted = if down {
                        (self.highlighted + 1) % count
                    } else {
                        (self.highlighted + count - 1) % count
                    };
                    let offset = self.highlighted as f32 / count.saturating_sub(1).max(1) as f32;
                    return operation::snap_to(
                        Id::from(target.id("references")),
                        scrollable::RelativeOffset { x: 0.0, y: offset },
                    );
                }
            }
            HandoffComposerAction::SelectAgent(_) => {}
            HandoffComposerAction::Choose => {
                let selected = self
                    .visible_references(i18n, execution.as_ref())
                    .get(self.highlighted)
                    .map(|(reference, _)| (reference.kind, reference.id.clone()));
                if let Some((kind, id)) = selected {
                    self.toggle_reference(instructions, execution, kind, id);
                }
            }
            HandoffComposerAction::Toggle(kind, id) => {
                self.toggle_reference(instructions, execution, kind, id);
            }
            HandoffComposerAction::ClearReferences => {
                if let Some(execution) = execution {
                    let tokens = ReferenceKind::ALL
                        .into_iter()
                        .filter_map(|kind| {
                            let ids = kind.ids_mut(execution).as_mut()?;
                            Some(std::mem::take(ids).into_iter().map(move |id| kind.token(&id)))
                        })
                        .flatten()
                        .collect::<Vec<_>>();
                    self.remove_reference_tokens(instructions, &tokens);
                }
                return operation::focus(Id::from(target.id("instructions")));
            }
            HandoffComposerAction::Model(action) => {
                if action == models::Action::Open {
                    self.query.clear();
                    self.menu = None;
                }
                if let Some(Ok(directory)) = &self.directory {
                    let context = directory.model_context();
                    let changes_selection = matches!(
                        action,
                        models::Action::Source(_)
                            | models::Action::DefaultModel
                            | models::Action::Model { .. }
                            | models::Action::Reasoning(_)
                    );
                    let closing = action == models::Action::Close;
                    // A profile can be rebound while the template is stored. A passive
                    // load for the new backend must never erase the old intent.
                    let action = if let models::Agent::Acp { backend, .. } = context.agent
                        && self.model.acp_native_selection().is_some_and(|s| s.backend != backend)
                    {
                        match action {
                            models::Action::Source(_) | models::Action::Close => action,
                            models::Action::Native(models::NativeAction::Reset) => {
                                self.model.restore_native(None);
                                models::Action::Native(models::NativeAction::Retry)
                            }
                            models::Action::Native(models::NativeAction::Retry) => {
                                self.invalidate_directory(execution.as_ref());
                                return Task::none();
                            }
                            _ => {
                                self.model.open = true;
                                self.model.invalidate_native();
                                return Task::none();
                            }
                        }
                    } else {
                        action
                    };
                    let task = self.model.update(context, &target.id("model"), action);
                    if closing {
                        self.dismiss_model(execution.as_ref());
                    } else if changes_selection {
                        self.commit_model(execution);
                    }
                    return task;
                }
            }
            HandoffComposerAction::NativeLoaded(reply) => {
                if let (Some(request), Some(Ok(directory))) = (&self.request, &self.directory)
                    && let HandoffModelAgent::Acp { backend, .. } = &directory.agent
                    && self.model.finish_native(&request.native_scope(backend), reply)
                {
                    self.commit_model(execution);
                }
            }
            HandoffComposerAction::RefreshDirectory => {
                self.invalidate_directory(execution.as_ref());
            }
        }
        Task::none()
    }

    fn commit_model(&self, execution: &mut Option<StepAgentExecutionOptions>) {
        let Some(directory) = self.directory() else { return };
        let context = directory.model_context();
        if !self.model.can_submit(context) {
            return;
        }
        let options = execution.get_or_insert_with(Default::default);
        options.acp_model_source = self.model.model.as_ref().and_then(|model| {
            matches!(context.agent, models::Agent::Acp { .. }).then_some(model.source)
        });
        options.acp_native_selection = self.model.acp_native_selection().cloned();
        options.model = self.model.model.as_ref().and_then(|model| model.model.clone());
        options.reasoning_effort = self.model.reasoning_effort;
    }

    fn dismiss_model(&mut self, execution: Option<&StepAgentExecutionOptions>) {
        self.model.open = false;
        let saved = model_from_options(execution);
        if self.model.native_pending()
            || self.model.model != saved.model
            || self.model.reasoning_effort != saved.reasoning_effort
            || self.model.acp_native_selection() != saved.acp_native_selection()
        {
            self.model.restore_selection(saved);
        }
    }

    pub(super) fn can_save(&self, handoff: &StepHandoff) -> bool {
        let StepHandoff::Agent { execution, .. } = handoff else { return true };
        if self.model.native_pending() {
            return false;
        }
        let saved = execution.as_ref().and_then(|o| o.acp_native_selection.as_ref());
        if saved.is_none() && self.model.acp_native_selection().is_none() {
            return self.model.native_error() != Some(
                vw_api_acp_model::native_options::AcpNativeError::Stale,
            );
        }
        saved == self.model.acp_native_selection()
            && self.directory().is_some_and(|dir| self.model.can_submit(dir.model_context()))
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
            self.remove_reference_tokens(instructions, &[token]);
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

    fn remove_reference_tokens(&mut self, instructions: &mut String, tokens: &[String]) {
        if tokens.is_empty() {
            return;
        }
        let mut updated = instructions
            .split_inclusive('\n')
            .filter(|line| !tokens.iter().any(|token| line.trim() == token.as_str()))
            .collect::<String>();
        for token in tokens {
            updated = updated.replace(token, "");
        }
        *instructions = updated;
        self.editor = text_editor::Content::with_text(instructions);
    }

    fn reference_label(&self, i18n: I18n, kind: ReferenceKind, id: &str) -> String {
        let directory = self.directory();
        if let Some(reference) = directory
            .into_iter()
            .flat_map(|directory| &directory.references)
            .find(|reference| reference.kind == kind && reference.id == id)
        {
            return if kind == ReferenceKind::Tool {
                localized_tool_name(i18n, id)
            } else {
                reference.label.clone()
            };
        }
        let status = if directory.is_none_or(|directory| directory.unavailable.contains(&kind)) {
            i18n.__("未验证")
        } else {
            i18n.__("不可用")
        };
        format!("{id} · {status}")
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
    let mut picker = models::Picker::new(selection, execution.reasoning_effort);
    picker.restore_native(execution.acp_native_selection.clone());
    picker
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
                    execution.acp_native_selection = None;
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

pub(super) fn saved_native_label(i18n: I18n, handoff: &StepHandoff) -> Option<String> {
    use vw_api_acp_model::native_options::{AcpNativeAddress, AcpNativeValue};
    let StepHandoff::Agent { execution: Some(options), .. } = handoff else { return None };
    let selection = options.acp_native_selection.as_ref()?;
    let clean = |value: &str| value.chars()
        .filter(|c| !c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .take(80).collect::<String>();
    let values = selection.values.iter().map(|entry| {
        let value = match &entry.value {
            AcpNativeValue::Select(id) => clean(id),
            AcpNativeValue::Boolean(on) => i18n.__(if *on { "开启" } else { "关" }).to_owned(),
        };
        match &entry.address {
            AcpNativeAddress::Config(id) => format!("{} = {value}", clean(id)),
            _ => value,
        }
    }).collect::<Vec<_>>();
    Some(values.join(" · "))
}

pub(super) fn view<'a>(
    i18n: I18n,
    target: HandoffTarget,
    handoff: &'a StepHandoff,
    state: Option<&'a HandoffComposer>,
    identities: &'a [HandoffIdentity],
    scope: Option<Element<'a, Message>>,
    appearance: ComposerAppearance<'a>,
) -> Element<'a, Message> {
    let fields = column![text(i18n.__("工作说明")).size(13)].spacing(7).width(Length::Fill);
    let (StepHandoff::Agent { execution, agent_id, .. }, Some(state)) = (handoff, state) else {
        return fields.into();
    };
    let send = move |action| {
        Message::WorkflowManager(WorkflowManagerMessage::HandoffComposer { target, action })
    };
    let field = ComposerEditor::new(&state.editor);
    let editor = field
        .plain_field(&appearance, false)
        .id(Id::from(target.id("instructions")))
        .placeholder(i18n.__("说明本步骤需要完成的工作"))
        .key_binding(field.key_binding(text_editor::Binding::from_key_press))
        .on_action(move |action| send(HandoffComposerAction::Edit(action)));
    let agents = || {
        Agents::new(identities.iter().filter(|identity| identity.is_agent).map(|identity| {
            AgentChoice {
                key: identity.id.clone(),
                label: i18n.__(&identity.label).to_owned(),
                presentation: identity.presentation.clone(),
                selected: identity.id == *agent_id,
                on_pick: Some(send(HandoffComposerAction::SelectAgent(identity.id.clone()))),
            }
        }))
        .search(&state.query, move |query| send(HandoffComposerAction::Search(query)))
        .configure(Message::WorkflowManager(WorkflowManagerMessage::ConfigureHandoffAgent(target)))
    };
    let mut model_controls = Vec::new();
    let mut directory_status = None;
    if let Some(directory) = state.directory() {
        if directory.models.is_none()
            || matches!(&directory.agent, HandoffModelAgent::Acp { sources: None, .. })
        {
            directory_status = Some(
                Element::from(action_button(
                    i18n.__("重试"),
                    HandoffComposerAction::RefreshDirectory,
                ))
                .map(send),
            );
        }
        model_controls.push(state.model.view_with_agents(
            directory.model_context(),
            i18n,
            &target.id("model"),
            Some(agents()),
            move |action| send(HandoffComposerAction::Model(action)),
        ));
    } else if !agent_id.is_empty() {
        let status: Element<'_, HandoffComposerAction> =
            if state.directory.as_ref().is_some_and(Result::is_err) {
                action_button(i18n.__("重试"), HandoffComposerAction::RefreshDirectory).into()
            } else {
                text(i18n.__("加载中…")).size(12).style(settings_muted_text_style).into()
            };
        directory_status = Some(status.map(send));
    }
    let workflow_enabled = execution.as_ref().is_some_and(|options| options.workflow_enabled);
    let workflow = container(workflow_toggle(
        i18n,
        workflow_enabled,
        send(HandoffComposerAction::Workflow(!workflow_enabled)),
    ))
    .id(Id::from(target.id("workflow")));
    let menu =
        |kind| composer_picker(i18n, target, execution.as_ref(), state, identities, agent_id, kind);
    let selected_agent =
        identities.iter().find(|identity| identity.is_agent && identity.id == *agent_id);
    let agent_label = selected_agent.map_or_else(
        || {
            if agent_id.is_empty() {
                i18n.__("请选择智能体").to_owned()
            } else {
                format!("{} ({agent_id})", i18n.__("当前接手人不可用"))
            }
        },
        |identity| identity.label.clone(),
    );
    let direct_picker = |kind: PickerKind, tab, label: String, icon| {
        let open = state.menu == Some(PickerMenu::Direct(kind));
        let toggle = send(if open {
            HandoffComposerAction::CloseContext
        } else {
            HandoffComposerAction::OpenPicker(kind)
        });
        session_tool_tab_picker(
            i18n,
            tab,
            open,
            label,
            icon,
            None,
            toggle,
            handoff_picker(
                open.then(|| {
                    if kind != PickerKind::Agent {
                        return menu(kind);
                    }
                    let status = if agent_id.is_empty() {
                        "请选择智能体"
                    } else if state.directory.as_ref().is_some_and(Result::is_err) {
                        "无法读取识矩模型目录"
                    } else {
                        "加载中…"
                    };
                    agents().panel(
                        i18n,
                        &target.id("model"),
                        container(text(i18n.__(status)).size(13).style(settings_muted_text_style))
                            .padding(14)
                            .into(),
                    )
                }),
                state,
                target,
                identities,
            ),
            (kind == PickerKind::Agent).then(|| Id::from(target.id("agent"))),
        )
    };
    let categories = state.menu.and_then(|menu| match menu {
        PickerMenu::Categories(kind) => Some(kind),
        PickerMenu::Direct(_) => None,
    });
    let open = categories.is_some();
    let add = send(if open {
        HandoffComposerAction::CloseContext
    } else {
        HandoffComposerAction::OpenContext
    });
    let trigger = reference_trigger(i18n, open, add.clone());
    let id = Id::from(target.id("add-reference"));
    let trigger = container(focusable_trigger(trigger, id.clone(), add)).id(id).into();
    let add = handoff_picker(
        categories.map(|selected| {
            selection_menu(
                i18n,
                PickerKind::CATEGORIES,
                selected,
                |kind| send(HandoffComposerAction::SelectCategory(kind)),
                |kind| menu(kind),
                None,
            )
        }),
        state,
        target,
        identities,
    )
    .view(trigger);
    if state.directory().is_none() {
        model_controls.push(direct_picker(
            PickerKind::Agent,
            SessionToolSelectorTab::Agent,
            agent_label,
            selected_agent.map(|identity| identity.presentation.icon(&identity.id)),
        ));
    }
    let editor = desktop_ui_controls::selectable_text::with_text_area_menu(
        i18n, &state.editor, field.view(editor.into()),
    );
    let mut composer = Composer::new(editor, appearance);
    composer.toolbar = Toolbar::desktop(
        Some(add),
        [
            workflow.into(),
            direct_picker(
                PickerKind::Reference(ReferenceKind::Tool),
                SessionToolSelectorTab::Tools,
                String::new(),
                None,
            ),
            direct_picker(
                PickerKind::Reference(ReferenceKind::Skill),
                SessionToolSelectorTab::Skills,
                String::new(),
                None,
            ),
        ]
        .into_iter()
        .chain(directory_status),
        model_controls,
    );
    composer.context = scope.into_iter().collect();
    if let Some(execution) = execution {
        let names = |kind: ReferenceKind| {
            kind.ids(execution)
                .iter()
                .flatten()
                .map(move |id| state.reference_label(i18n, kind, id))
        };
        let tools = names(ReferenceKind::Tool).chain(names(ReferenceKind::Mcp)).collect::<Vec<_>>();
        let skills = names(ReferenceKind::Skill).collect::<Vec<_>>();
        composer.context_card =
            selected_context_summary(i18n, &tools, &skills, &[]).map(|summary| {
                let adjust = if !skills.is_empty() {
                    HandoffComposerAction::OpenPicker(PickerKind::Reference(ReferenceKind::Skill))
                } else if matches!(execution.tool_ids.as_deref(), Some(ids) if !ids.is_empty()) {
                    HandoffComposerAction::OpenPicker(PickerKind::Reference(ReferenceKind::Tool))
                } else {
                    HandoffComposerAction::SelectCategory(PickerKind::Reference(ReferenceKind::Mcp))
                };
                selected_context_card(
                    i18n,
                    summary,
                    &composer.appearance.chrome,
                    send(adjust),
                    send(HandoffComposerAction::ClearReferences),
                )
            });
    }
    let mut fields = fields.push(composer.view());
    if !state.can_save(handoff) && let Some(label) = saved_native_label(i18n, handoff) {
        fields = fields.push(text(format!("{} · {label}", i18n.__("未验证")))
            .size(12).wrapping(text::Wrapping::WordOrGlyph).style(settings_muted_text_style));
    }
    fields.into()
}

fn handoff_picker<'a>(
    menu: Option<Element<'a, Message>>,
    state: &'a HandoffComposer,
    target: HandoffTarget,
    identities: &'a [HandoffIdentity],
) -> Picker<'a, Message> {
    use HandoffComposerAction::*;
    let message = move |action| {
        Message::WorkflowManager(WorkflowManagerMessage::HandoffComposer { target, action })
    };
    Picker::new(menu, message(CloseContext))
        .on_key_press(move |key| {
            let action = match key {
                Key::Named(Named::ArrowDown) => Navigate(true),
                Key::Named(Named::ArrowUp) => Navigate(false),
                Key::Named(Named::ArrowLeft)
                    if matches!(state.menu, Some(PickerMenu::Categories(Some(_)))) =>
                {
                    ReturnToCategories
                }
                Key::Named(Named::Enter | Named::ArrowRight)
                    if state.menu == Some(PickerMenu::Categories(None)) =>
                {
                    SelectCategory(PickerKind::CATEGORIES.get(state.highlighted)?.0)
                }
                Key::Named(Named::Enter) => match state.menu.and_then(PickerMenu::kind) {
                    Some(PickerKind::Agent) => SelectAgent(
                        state.visible_agents(identities).get(state.highlighted)?.id.clone(),
                    ),
                    Some(PickerKind::Reference(_)) => Choose,
                    None => return None,
                },
                _ => return None,
            };
            Some(message(action))
        })
}

fn composer_picker<'a>(
    i18n: I18n,
    target: HandoffTarget,
    execution: Option<&StepAgentExecutionOptions>,
    state: &HandoffComposer,
    identities: &[HandoffIdentity],
    agent_id: &str,
    kind: PickerKind,
) -> Element<'a, Message> {
    let send = move |action| {
        Message::WorkflowManager(WorkflowManagerMessage::HandoffComposer { target, action })
    };
    let search = picker_search(
        i18n.__(kind.placeholder()),
        &state.query,
        Some(Id::from(target.id("search"))),
        move |query| send(HandoffComposerAction::Search(query)),
    );
    match kind {
        PickerKind::Agent => {
            let agents = state.visible_agents(identities).into_iter().map(|identity| AgentChoice {
                key: identity.id.clone(),
                label: i18n.__(&identity.label).to_owned(),
                presentation: identity.presentation.clone(),
                selected: identity.id == agent_id,
                on_pick: Some(send(HandoffComposerAction::SelectAgent(identity.id.clone()))),
            });
            let list = agent_list(
                i18n,
                &state.query,
                agents,
                true,
                Some(Id::from(target.id("references"))),
                false,
            );
            agent_picker_panel(
                i18n,
                column![search, list].spacing(8).into(),
                Message::WorkflowManager(WorkflowManagerMessage::ConfigureHandoffAgent(target)),
            )
        }
        PickerKind::Reference(kind) => {
            let list = reference_list(i18n, target, execution, state, kind).map(send);
            picker_panel(None, column![search, list].spacing(8).into())
        }
    }
}

fn reference_list<'a>(
    i18n: I18n,
    target: HandoffTarget,
    execution: Option<&StepAgentExecutionOptions>,
    composer: &HandoffComposer,
    kind: ReferenceKind,
) -> Element<'a, HandoffComposerAction> {
    let mut results = column![].spacing(4);
    let mut previous_group = None;
    let visible = composer.visible_references(i18n, execution);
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
        let action = HandoffComposerAction::Toggle(reference.kind, reference.id.clone());
        let control = match reference.kind {
            ReferenceKind::Skill => {
                let subtitle = if reference.description.trim().is_empty() {
                    reference.id.clone()
                } else {
                    reference.description.clone()
                };
                skill_option(ComposerIcon::Skill, label, subtitle, checked, highlighted, action)
            }
            ReferenceKind::Tool | ReferenceKind::Mcp => {
                tool_option(label, checked, highlighted, action)
            }
        };
        results = results.push(control);
    }
    let mut panel = column![].spacing(7);
    if composer.request.as_ref().is_some_and(|request| request.project.is_none()) {
        panel = panel.push(
            text(i18n.__("项目专属引用需在项目交接中选择。"))
                .size(12)
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(settings_muted_text_style),
        );
    }
    let unavailable = match &composer.directory {
        Some(Ok(directory)) => directory.unavailable.contains(&kind),
        Some(Err(_)) => true,
        None => false,
    };
    let project_mcp = kind == ReferenceKind::Mcp
        && composer.request.as_ref().is_some_and(|request| request.project.is_none());
    if unavailable && !project_mcp {
        panel = panel.push(action_button(i18n.__("重试"), HandoffComposerAction::RefreshDirectory));
    } else if composer.directory.is_none() && composer.request.is_some() {
        panel = panel.push(text(i18n.__("加载中…")).size(12));
    } else if !has_results {
        panel = panel.push(text(i18n.__("没有可选引用")).size(12));
    }
    if has_results {
        panel = panel.push(selector_list(results, true, Some(Id::from(target.id("references")))));
    }
    panel.into()
}

impl HandoffComposer {
    fn invalidate_directory(&mut self, execution: Option<&StepAgentExecutionOptions>) {
        self.model.restore_selection(model_from_options(execution));
        self.request = None;
        self.directory = None;
        self.menu = None;
        self.model.open = false;
    }
}

fn step_agent(handoff: &StepHandoff) -> Option<(&str, Option<&StepAgentExecutionOptions>)> {
    match handoff {
        StepHandoff::Agent { agent_id, execution, .. } => Some((agent_id, execution.as_ref())),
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
            let active = draft.active_status();
            for (index, status) in draft.statuses.iter_mut().enumerate() {
                if let (Some(composer), Some((_, execution))) =
                    (&mut status.composer, step_agent(&status.handoff))
                {
                    if index == active {
                        requests.extend(composer.begin_directory(
                            generation, None, scope, &status.handoff, &draft.id, &status.key, 0,
                        ));
                    } else if composer.request.as_ref().is_some_and(|r|
                        composer.directory.is_none() || &r.scope != scope || r.workflow != draft.id || r.step != status.key
                    ) {
                        composer.invalidate_directory(execution);
                    } else if composer.model.open || composer.model.native_pending() {
                        composer.dismiss_model(execution);
                    }
                }
            }
        }
        if let Some(drawer) = &mut self.project_drawer
            && let Some(step) = &mut drawer.step
            && let (Some(composer), Some((_, execution))) = (&mut step.composer, step_agent(&step.handoff))
        {
            if visible_project == Some(drawer.path.as_str()) {
                requests.extend(composer.begin_directory(
                    generation,
                    visible_project,
                    scope,
                    &step.handoff,
                    self.project_workflow.as_ref().and_then(|p| p.definition.as_ref())
                        .map_or("", |w| w.id.as_str()),
                    &step.key,
                    self.project_generation,
                ));
            } else {
                composer.invalidate_directory(execution);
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
                let active = draft.active_status();
                draft.statuses.get_mut(active)?.composer.as_mut()
                    .filter(|composer| composer.request.as_ref() == Some(request))
            })
        };
        let Some(composer) = composer else { return false };
        if composer.directory.is_some() {
            return false;
        }
        if result.is_ok() && composer.menu == Some(PickerMenu::Direct(PickerKind::Agent)) {
            composer.menu = None;
            composer.query.clear();
            composer.model.open = true;
        }
        composer.directory = Some(result);
        true
    }

    pub fn handoff_native_picker(
        &mut self,
        target: HandoffTarget,
    ) -> Option<(&HandoffDirectoryRequest, &str, &mut models::Picker)> {
        let composer = match target {
            HandoffTarget::Draft(index) => {
                let draft = self.draft.as_mut()?;
                if draft.active_status() != index { return None; }
                draft.statuses.get_mut(index)?.composer.as_mut()?
            }
            HandoffTarget::Project => self.project_drawer.as_mut()?.step.as_mut()?.composer.as_mut()?,
        };
        let HandoffModelAgent::Acp { backend, .. } =
            &composer.directory.as_ref()?.as_ref().ok()?.agent else { return None };
        Some((composer.request.as_ref()?, backend, &mut composer.model))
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
                    if index != draft.active_status() {
                        return None;
                    }
                    let step = draft.statuses.get_mut(index)?;
                    Some((&mut step.handoff, &mut step.composer, &draft.identities))
                })
            }
            HandoffTarget::Project => self.project_drawer.as_mut().and_then(|drawer| {
                self.project_workflow
                    .as_ref()
                    .filter(|project| project.path == drawer.path && !project.busy)?;
                let step = drawer.step.as_mut()?;
                Some((&mut step.handoff, &mut step.composer, &drawer.identities))
            }),
            _ => None,
        };
        let Some((handoff, composer, identities)) = fields else { return Task::none() };
        if let HandoffComposerAction::SelectAgent(id) = &action {
            if !identities.iter().any(|identity| identity.is_agent && identity.id == *id) {
                return Task::none();
            }
            let keep_open = composer.as_ref().is_some_and(|composer| {
                composer.model.open || composer.menu == Some(PickerMenu::Direct(PickerKind::Agent))
            });
            let mut updated = handoff.clone();
            if let StepHandoff::Agent { agent_id, .. } = &mut updated
                && *agent_id != *id
            {
                agent_id.clone_from(id);
                set_handoff(handoff, composer, updated);
            }
            if keep_open && let Some(composer) = composer.as_mut() {
                if composer.directory().is_none() {
                    composer.menu = Some(PickerMenu::Direct(PickerKind::Agent));
                    composer.query.clear();
                }
                return Task::none();
            }
            return composer.as_mut().map_or_else(Task::none, |composer| {
                composer.update(
                    handoff,
                    target,
                    HandoffComposerAction::CloseContext,
                    i18n,
                    identities,
                )
            });
        }
        composer.as_mut().map_or_else(Task::none, |composer| {
            composer.update(handoff, target, action, i18n, identities)
        })
    }
}
