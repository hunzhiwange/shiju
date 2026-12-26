use super::handoff_composer::{self, HandoffComposer};
use super::view::{
    HandoffKind, handoff_destination, handoff_kind_picker, handoff_member, input_row,
};
use super::*;
use desktop_assets::assets::Icon;
use desktop_chat_input::input_panel::composer::ComposerAppearance;
use desktop_i18n::I18n;
use desktop_ui_controls::icons::default_acp_icon;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_HEIGHT, SETTINGS_CONTROL_TEXT_SIZE,
    icons::{icon_btn_svg_style, icon_svg},
    settings_close_button, settings_divider, settings_panel_style,
};
use iced::widget::{column, svg};

#[derive(Debug, Clone)]
pub enum ProjectWorkflowDrawerEvent {
    Open(String),
    OpenStageModal { path: String, status_key: String },
    Close,
    Manage,
    Reload,
    EditStep(Option<String>),
    ChangeHandoff(StepHandoff),
    TogglePreview,
    SaveHandoff,
}

#[derive(Debug, Clone)]
pub(super) struct ProjectWorkflowDrawer {
    pub(super) path: String,
    is_modal: bool,
    pub(super) identities: Vec<HandoffIdentity>,
    pub(super) step: Option<StepEditor>,
}

#[derive(Debug, Clone)]
pub(super) struct StepEditor {
    pub(super) key: String,
    original: StepHandoff,
    pub(super) handoff: StepHandoff,
    pub(super) composer: Option<HandoffComposer>,
    preview_open: bool,
}

pub struct ProjectWorkflowHandoffEdit {
    pub generation: u64,
    pub status_key: String,
    pub handoff: StepHandoff,
    pub expected_workflow: Option<TaskPoolWorkflowSnapshotDto>,
}

impl WorkflowManagerState {
    pub fn open_project_drawer(&mut self, path: String) {
        self.dismiss_dialogs();
        self.project_drawer = Some(ProjectWorkflowDrawer {
            path,
            is_modal: false,
            identities: Vec::new(),
            step: None,
        });
    }

    pub fn open_project_handoff_modal(&mut self, path: String, status_key: &str) -> bool {
        let Some(step) = self
            .project_workflow(Some(&path))
            .filter(|project| !project.busy)
            .and_then(|project| project.definition.as_ref())
            .and_then(|workflow| StepEditor::from_workflow(workflow, status_key))
        else {
            return false;
        };
        self.dismiss_dialogs();
        self.project_drawer = Some(ProjectWorkflowDrawer {
            path,
            is_modal: true,
            identities: Vec::new(),
            step: Some(step),
        });
        true
    }

    pub fn close_project_drawer(&mut self) {
        if self.project_drawer.take().is_some() {
            self.dismiss_dialogs();
        }
    }

    pub fn project_drawer_path(&self) -> Option<&str> {
        self.project_drawer
            .as_ref()
            .filter(|drawer| !drawer.is_modal)
            .map(|drawer| drawer.path.as_str())
    }

    pub fn project_handoff_modal_path(&self) -> Option<&str> {
        self.project_drawer
            .as_ref()
            .filter(|drawer| drawer.is_modal)
            .map(|drawer| drawer.path.as_str())
    }

    pub fn set_handoff_identities(&mut self, identities: Vec<HandoffIdentity>) {
        if let Some(drawer) = &mut self.project_drawer {
            drawer.identities.clone_from(&identities);
        }
        if let Some(draft) = &mut self.draft {
            draft.identities = identities;
        }
    }

    pub(super) fn update_project_drawer(&mut self, event: ProjectWorkflowDrawerEvent) {
        use ProjectWorkflowDrawerEvent::*;
        let Some(drawer) = &mut self.project_drawer else { return };
        let Some(project) = self
            .project_workflow
            .as_ref()
            .filter(|project| project.path == drawer.path && !project.busy)
        else {
            return;
        };
        match event {
            EditStep(key) => {
                drawer.step = key.and_then(|key| {
                    StepEditor::from_workflow(project.definition.as_ref()?, &key)
                });
            }
            ChangeHandoff(handoff) => {
                if let Some(step) = &mut drawer.step {
                    if HandoffKind::from(&step.handoff) != HandoffKind::from(&handoff) {
                        step.preview_open = false;
                    }
                    handoff_composer::set_handoff(&mut step.handoff, &mut step.composer, handoff);
                }
            }
            TogglePreview => {
                if let Some(step) = &mut drawer.step {
                    step.preview_open = !step.preview_open;
                }
            }
            _ => {}
        }
    }

    pub fn begin_project_handoff_edit(&mut self, path: &str) -> Option<ProjectWorkflowHandoffEdit> {
        let drawer = self.project_drawer.as_ref().filter(|drawer| drawer.path == path)?;
        let step = drawer.step.as_ref().filter(|step| step.can_save())?;
        let project = self.project_workflow.as_mut().filter(|project| {
            project.path == path && project.definition.is_some() && !project.busy
        })?;
        project.busy = true;
        project.error = None;
        self.project_generation = self.project_generation.wrapping_add(1);
        Some(ProjectWorkflowHandoffEdit {
            generation: self.project_generation,
            status_key: step.key.clone(),
            handoff: step.handoff.clone(),
            expected_workflow: project.snapshot.clone(),
        })
    }

    pub(super) fn finish_project_drawer_save(&mut self, path: &str) {
        if self.project_handoff_modal_path() == Some(path) {
            self.project_drawer = None;
        } else if let Some(drawer) = &mut self.project_drawer
            && drawer.path == path
        {
            drawer.step = None;
        }
    }
}

impl StepEditor {
    fn from_workflow(workflow: &TaskWorkflow, key: &str) -> Option<Self> {
        let status = workflow.statuses.iter().find(|status| status.key == key)?;
        if !handoff_editable(status) {
            return None;
        }
        let handoff = workflow.steps.iter().find(|step| step.status_key == key)?.handoff.clone();
        Some(Self::new(key.to_owned(), handoff))
    }

    fn new(key: String, handoff: StepHandoff) -> Self {
        Self {
            key,
            original: handoff.clone(),
            composer: HandoffComposer::new(&handoff),
            handoff,
            preview_open: false,
        }
    }

    fn can_save(&self) -> bool {
        self.handoff != self.original
            && self.composer.as_ref().is_none_or(|composer| composer.can_save(&self.handoff))
            && match &self.handoff {
                StepHandoff::KeepAssignee => true,
                StepHandoff::Member { member_id } => !member_id.is_empty(),
                StepHandoff::Agent { agent_id, instructions, .. } => {
                    !agent_id.is_empty() && !instructions.trim().is_empty()
                }
            }
    }
}

fn event(event: ProjectWorkflowDrawerEvent) -> Message {
    Message::WorkflowManager(WorkflowManagerMessage::ProjectDrawer(event))
}

pub(super) fn handoff_editable(status: &OwnedStatusDefinition) -> bool {
    status.enabled && !matches!(status.role, StatusRole::Done | StatusRole::Archived)
}

pub fn project_drawer<'a>(
    state: &'a WorkflowManagerState,
    i18n: I18n,
    path: &'a str,
    appearance: &ComposerAppearance<'a>,
) -> Element<'a, Message> {
    use ProjectWorkflowDrawerEvent::*;

    let project = state.project_workflow(Some(path));
    let workflow = project.and_then(|project| project.definition.as_ref());
    let title = workflow
        .and_then(|workflow| i18n.format("「%s」工作流", &[i18n.__(&workflow.label).into()]).ok())
        .unwrap_or_else(|| i18n.__("任务工作流").into());
    let header = column![
        row![
            text(title).size(19).width(Length::Fill).wrapping(text::Wrapping::WordOrGlyph),
            settings_close_button(event(Close)),
        ]
        .spacing(7)
        .align_y(Alignment::Start),
        muted(i18n.__("交接设置仅应用于当前项目。")),
    ]
    .spacing(6);
    let busy = project.is_none_or(|project| project.busy);
    let drawer = state.project_drawer.as_ref().filter(|drawer| drawer.path == path);
    let presets = state.workflows.iter().map(|item| item.definition.id.clone());
    let selected = workflow.map(|workflow| workflow.id.clone());
    let chooser = settings_select(presets, selected, move |workflow_id| {
        Message::WorkflowManager(WorkflowManagerMessage::RequestProjectWorkflow {
            path: path.to_owned(),
            workflow_id,
        })
    })
    .format_labels(|id| {
        state
            .workflows
            .iter()
            .find(|item| item.definition.id == *id)
            .map_or_else(|| id.clone(), |item| i18n.__(&item.definition.label).to_owned())
    })
    .trigger_label(i18n.__("切换工作流"))
    .menu_min_width(190.0)
    .disabled(
        busy || state.lifecycles_loading || drawer.is_some_and(|drawer| drawer.step.is_some()),
    );
    let manage = button(
        text(i18n.__("管理工作流"))
            .size(SETTINGS_CONTROL_TEXT_SIZE)
            .height(Length::Fill)
            .align_y(Alignment::Center),
    )
    .height(SETTINGS_CONTROL_HEIGHT)
    .padding([0, 14])
    .style(rounded_action_btn_style)
    .on_press(event(Manage));
    let controls = row![chooser, manage].spacing(8).align_y(Alignment::Center).wrap();
    let mut body = column![].spacing(6).width(Length::Fill);
    if let Some(error) =
        project.and_then(|project| project.error.as_ref()).or(state.lifecycles_error.as_ref())
    {
        let refresh = if workflow.is_some() { "刷新" } else { "重试" };
        body = body.push(muted(error)).push(action(i18n.__(refresh), (!busy).then_some(Reload)));
    } else if busy {
        body = body.push(muted(i18n.__("加载中…")));
    }
    if let (Some(workflow), Some(drawer)) = (workflow, drawer) {
        for step in &workflow.steps {
            let Some(status) =
                workflow.statuses.iter().find(|status| status.key == step.status_key)
            else {
                continue;
            };
            let editing = drawer.step.as_ref().filter(|editor| editor.key == status.key);
            body =
                body.push(step_row(i18n, drawer, status, &step.handoff, busy, editing.is_some()));
            if let Some(editor) = editing {
                let fields = step_fields(i18n, drawer, workflow, status, editor, appearance)
                    .push(settings_divider())
                    .push(step_actions(i18n, editor, busy, EditStep(None)));
                body = body.push(
                    container(fields).width(Length::Fill).padding(10).style(settings_panel_style),
                );
            }
        }
    }
    let content = scrollable(
        container(body)
            .width(Length::Fill)
            .padding(iced::Padding::default().right(WORKFLOW_SCROLL_RIGHT_GUTTER)),
    )
    .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
    .height(Length::Fill);
    container(column![header, controls, content].spacing(14))
        .padding([18, 14])
        .height(Length::Fill)
        .width(Length::Fill)
        .style(settings_panel_style)
        .into()
}

pub(super) fn project_handoff_modal<'a>(
    state: &'a WorkflowManagerState,
    i18n: I18n,
    appearance: &ComposerAppearance<'a>,
) -> Option<Element<'a, Message>> {
    use desktop_ui_controls::system_settings_common::panels::{
        settings_error_banner, settings_modal_header, settings_modal_layout,
    };

    let drawer = state.project_drawer.as_ref().filter(|drawer| drawer.is_modal)?;
    let project = state.project_workflow(Some(&drawer.path))?;
    let workflow = project.definition.as_ref()?;
    let editor = drawer.step.as_ref()?;
    let status = workflow.statuses.iter().find(|status| status.key == editor.key)?;
    let title = column![
        text(i18n.__("编辑项目交接")).size(18),
        text(i18n.__(&status.label)).size(15).wrapping(text::Wrapping::WordOrGlyph),
        muted(i18n.__("交接设置仅应用于当前项目。")),
    ]
    .spacing(4);
    let header = column![
        settings_modal_header(
            title,
            settings_close_button(event(ProjectWorkflowDrawerEvent::Close))
        ),
        settings_divider(),
    ]
    .spacing(10);
    let body = step_fields(i18n, drawer, workflow, status, editor, appearance);
    let actions = step_actions(i18n, editor, project.busy, ProjectWorkflowDrawerEvent::Close);
    let mut footer = column![settings_divider()].spacing(10).width(Length::Fill);
    if let Some(error) = &project.error {
        footer = footer.push(settings_error_banner(error.as_str()));
    }
    let footer = footer.push(container(actions.wrap()).align_right(Length::Fill));
    Some(
        settings_modal_layout(header, body, Some(footer.into()))
            .width(Length::Fill)
            .max_width(940)
            .height(Length::Fill)
            .max_height(650)
            .into(),
    )
}

fn step_row<'a>(
    i18n: I18n,
    drawer: &'a ProjectWorkflowDrawer,
    status: &'a OwnedStatusDefinition,
    handoff: &'a StepHandoff,
    busy: bool,
    editing: bool,
) -> Element<'a, Message> {
    use ProjectWorkflowDrawerEvent::EditStep;
    let editable = handoff_editable(status);
    let (label, icon) = if !status.enabled {
        (i18n.__("已停用"), None)
    } else if !editable {
        (i18n.__("不交接"), None)
    } else {
        match handoff {
            StepHandoff::KeepAssignee => (i18n.__("负责人不变"), None),
            StepHandoff::Member { member_id } => {
                let icon = icon_svg(Icon::Person, 13.0).into();
                (identity_label(drawer, member_id, false), Some(icon))
            }
            StepHandoff::Agent { agent_id, .. } => {
                (identity_label(drawer, agent_id, true), Some(default_acp_icon(13.0)))
            }
        }
    };
    let label = handoff_composer::saved_native_label(i18n, handoff)
        .map_or_else(|| label.to_owned(), |model| format!("{label} · {model}"));
    let trailing = row(icon)
        .push(text(label).size(12).wrapping(text::Wrapping::WordOrGlyph).style(settings_muted_text_style))
        .extend(editable.then(|| {
            icon_svg(if editing { Icon::ChevronDown } else { Icon::ChevronRight }, 13.0)
                .style(icon_btn_svg_style)
                .into()
        }))
        .spacing(5)
        .align_y(Alignment::Center);
    let contents = row![
        stage_role_icon(status.role),
        text(i18n.__(&status.label))
            .size(14)
            .width(Length::Fill)
            .wrapping(text::Wrapping::WordOrGlyph),
        container(trailing).max_width(160),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if editable {
        button(contents)
            .width(Length::Fill)
            .padding([8, 10])
            .style(rounded_action_btn_style)
            .on_press_maybe(
                (!busy).then(|| event(EditStep((!editing).then(|| status.key.clone())))),
            )
            .into()
    } else {
        container(contents).width(Length::Fill).padding([8, 10]).style(settings_panel_style).into()
    }
}

pub(super) fn stage_role_icon(role: StatusRole) -> svg::Svg<'static> {
    let icon = match role {
        StatusRole::Backlog => Icon::CircleDashed,
        StatusRole::Planning
        | StatusRole::Executing
        | StatusRole::ReviewReady
        | StatusRole::Review
        | StatusRole::Merging => Icon::CircleHalf,
        StatusRole::Done => Icon::CheckCircle,
        StatusRole::Failed | StatusRole::Archived => Icon::XCircle,
        StatusRole::Paused => Icon::PauseCircle,
        _ => Icon::Circle,
    };
    icon_svg(icon, 15.0).style(move |theme, _| {
        let palette = theme.extended_palette();
        let color = match role {
            StatusRole::Planning | StatusRole::Executing => palette.warning.strong.color,
            StatusRole::ReviewReady | StatusRole::Review => palette.success.strong.color,
            StatusRole::Done => palette.primary.strong.color,
            StatusRole::Failed => palette.danger.strong.color,
            _ => theme.palette().text.scale_alpha(0.62),
        };
        svg::Style { color: Some(color) }
    })
}

fn step_fields<'a>(
    i18n: I18n,
    drawer: &'a ProjectWorkflowDrawer,
    workflow: &TaskWorkflow,
    status: &OwnedStatusDefinition,
    editor: &'a StepEditor,
    appearance: &ComposerAppearance<'a>,
) -> iced::widget::Column<'a, Message> {
    use ProjectWorkflowDrawerEvent::*;
    let change = |handoff| event(ChangeHandoff(handoff));
    let field = |label: &'static str, control: Element<'a, Message>| {
        let label = text(i18n.__(label)).size(13);
        if drawer.is_modal {
            input_row(label, control)
        } else {
            column![label, control].spacing(4).into()
        }
    };
    let mode = handoff_kind_picker(i18n, &editor.handoff, false, change);
    let fields = column![field("接手方式", mode)].width(Length::Fill).spacing(12);
    if let StepHandoff::Member { member_id } = &editor.handoff {
        return fields.push(field(
            "成员",
            column![
                handoff_member(i18n, &drawer.identities, member_id, change),
                muted(i18n.__("只更新负责人")),
            ]
            .spacing(4)
            .into(),
        ));
    }
    if let StepHandoff::Agent { instructions, completion_status_key, return_status_key, .. } =
        &editor.handoff
    {
        let statuses = WorkflowDraft::from_workflow(workflow.clone()).statuses;
        let completion = handoff_destination(
            i18n,
            &statuses,
            &status.key,
            false,
            completion_status_key.clone(),
            &editor.handoff,
            change,
        );
        let send_back = handoff_destination(
            i18n,
            &statuses,
            &status.key,
            true,
            return_status_key.clone(),
            &editor.handoff,
            change,
        );
        let target = HandoffTarget::Project;
        let scope = std::path::Path::new(&drawer.path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&drawer.path);
        let project = row![
            icon_svg(Icon::FolderClosed, 15.0).style(icon_btn_svg_style),
            text(scope).size(13),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let composer = handoff_composer::view(
            i18n,
            target,
            &editor.handoff,
            editor.composer.as_ref(),
            &drawer.identities,
            Some(project.into()),
            appearance.clone(),
        );
        let mut instructions_group = column![
            composer,
            muted(i18n.__("任务进入时排队执行")),
            action(
                i18n.__(if editor.preview_open {
                    "收起说明预览"
                } else {
                    "预览智能体收到的说明"
                }),
                (!instructions.trim().is_empty()).then_some(TogglePreview),
            ),
        ]
        .spacing(7);
        if editor.preview_open && !instructions.trim().is_empty() {
            instructions_group = instructions_group.push(
                container(muted(instructions))
                    .width(Length::Fill)
                    .padding(8)
                    .style(settings_panel_style),
            );
        }
        return fields
            .push(instructions_group)
            .push(field("完成后进入", completion))
            .push(field("退回时进入", send_back));
    }
    fields
}

fn step_actions(
    i18n: I18n,
    editor: &StepEditor,
    busy: bool,
    cancel: ProjectWorkflowDrawerEvent,
) -> iced::widget::Row<'static, Message> {
    use ProjectWorkflowDrawerEvent::SaveHandoff;

    row![
        action(i18n.__("取消"), (!busy).then_some(cancel)),
        button(text(i18n.__(if busy { "保存中…" } else { "保存" })).size(13))
            .padding([6, 10])
            .style(primary_action_btn_style)
            .on_press_maybe((!busy && editor.can_save()).then(|| event(SaveHandoff))),
    ]
    .spacing(7)
}

fn identity_label<'a>(drawer: &'a ProjectWorkflowDrawer, id: &'a str, is_agent: bool) -> &'a str {
    drawer
        .identities
        .iter()
        .find(|identity| identity.is_agent == is_agent && identity.id == id)
        .map_or(id, |identity| &identity.label)
}

fn muted(label: &str) -> iced::widget::Text<'_> {
    text(label).size(12).wrapping(text::Wrapping::WordOrGlyph).style(settings_muted_text_style)
}

fn action<'a>(label: &'a str, message: Option<ProjectWorkflowDrawerEvent>) -> Element<'a, Message> {
    button(text(label).size(13))
        .padding([6, 10])
        .style(rounded_action_btn_style)
        .on_press_maybe(message.map(event))
        .into()
}
