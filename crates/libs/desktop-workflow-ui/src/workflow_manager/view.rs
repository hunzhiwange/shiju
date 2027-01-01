use super::handoff_composer;
use super::project_drawer::{handoff_editable, project_handoff_modal, stage_role_icon};
use super::status_catalog::{StatusCatalogRow, status_catalog};
use super::*;
use desktop_assets::assets::Icon;
use desktop_chat_input::input_panel::composer::ComposerAppearance;
use desktop_ui_controls::selectable_text::markdown_selection::SelectionMessage;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_PAGE_TITLE_SIZE,
    help::localized_selectable_settings_help_modal,
    icons::icon_btn,
    panels::{
        settings_inactive_view, settings_modal_overlay_with_escape, with_settings_modal_escape,
    },
    settings_divider, settings_group_header, settings_section_card_style, settings_section_content,
};
use iced::widget::column;
use vw_api_acp_model::acp_model_source::AcpModelSource;

#[cfg(test)]
#[path = "form_controls_tests.rs"]
mod form_controls_tests;

pub fn view<'a>(
    state: &'a WorkflowManagerState,
    i18n: desktop_i18n::I18n,
    theme: &Theme,
    project_path: Option<&'a str>,
    copied_help: Option<u64>,
    appearance: ComposerAppearance<'a>,
) -> Element<'a, Message> {
    let page = view_content(state, i18n, theme, project_path, &appearance);
    with_dialog(state, i18n, copied_help, page, |message| message, &appearance)
}

pub fn view_content<'a>(
    state: &'a WorkflowManagerState,
    i18n: desktop_i18n::I18n,
    theme: &Theme,
    project_path: Option<&'a str>,
    appearance: &ComposerAppearance<'a>,
) -> Element<'a, Message> {
    view_content_at(state, state.active_tab, i18n, theme, project_path, appearance)
}

pub fn view_content_at<'a>(
    state: &'a WorkflowManagerState,
    selected: WorkflowManagerTab,
    i18n: desktop_i18n::I18n,
    theme: &Theme,
    project_path: Option<&'a str>,
    appearance: &ComposerAppearance<'a>,
) -> Element<'a, Message> {
    let project = state.project_workflow(project_path);
    let body: Element<'_, Message> = match selected {
        WorkflowManagerTab::LifecycleDefinition => {
            let editor = build_editor(i18n, state, project_path, project, theme, appearance);
            if state.draft.is_some() {
                editor
            } else {
                let list = build_workflow_list(i18n, state, project_path, project);
                row![
                    container(list).width(Length::FillPortion(1)).max_width(290).height(Length::Fill),
                    container(editor).width(Length::FillPortion(2)).height(Length::Fill),
                ]
                .spacing(16)
                .align_y(Alignment::Start)
                .into()
            }
        }
        WorkflowManagerTab::StatusCatalog => {
            build_status_catalog(i18n, state, theme, project_path, project)
        }
    };

    let mut header_actions = row![
        button(text(i18n.__("刷新")).size(13))
            .padding([9, 14])
            .style(rounded_action_btn_style)
            .on_press(Message::WorkflowManager(WorkflowManagerMessage::RefreshLifecycles)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    if selected == WorkflowManagerTab::LifecycleDefinition && state.draft.is_none() {
        header_actions = header_actions.push(workflow_action(
            i18n.__("新建"),
            WorkflowManagerMessage::StartNew,
            primary_action_btn_style,
        ));
    }

    let content = column![
        settings_section_content(
            column![
                row![
                    text(i18n.__("工作流")).size(SETTINGS_PAGE_TITLE_SIZE),
                    icon_btn(
                        Icon::QuestionCircle,
                        i18n.__("帮助"),
                        Some(Message::WorkflowManager(WorkflowManagerMessage::ToggleStatusRoleHelp)),
                    ),
                    Space::new().width(Length::Fill),
                    header_actions,
                ]
                .spacing(16)
                .align_y(Alignment::Center),
                workflow_manager_tabs(i18n, selected),
            ]
            .spacing(12)
        ),
        body,
    ]
    .spacing(16)
    .padding(WORKFLOW_PAGE_PADDING)
    .width(Length::Fill)
    .height(Length::Fill);

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|theme: &Theme| {
            let palette = theme.extended_palette();
            iced::widget::container::Style {
                background: Some(palette.background.base.color.into()),
                ..Default::default()
            }
        })
        .into()
}

pub fn with_dialog<'a, M: SelectionMessage + 'static>(
    state: &'a WorkflowManagerState,
    i18n: desktop_i18n::I18n,
    copied_help: Option<u64>,
    page: Element<'a, M>,
    map: impl Fn(Message) -> M + 'static,
    appearance: &ComposerAppearance<'a>,
) -> Element<'a, M> {
    if let Some(confirmation) = &state.pending_confirmation {
        let close =
            map(Message::WorkflowManager(WorkflowManagerMessage::CancelPendingConfirmation));
        with_settings_modal_escape(
            iced::widget::stack![
                settings_inactive_view(page),
                workflow_confirmation_dialog(i18n, confirmation).map(map),
            ]
            .into(),
            close,
        )
    } else if state.show_status_role_help {
        let close = map(Message::WorkflowManager(WorkflowManagerMessage::ToggleStatusRoleHelp));
        let help = [
            i18n.__("进入步骤时按配置保留负责人、交给成员或交给智能体。"),
            i18n.__(
                "智能体在任务实际进入步骤后才排队，保存工作流不会启动执行。有可用名额时开始处理。",
            ),
            i18n.__("完成或退回由当前负责人明确更新步骤；一次执行结束只记录执行结果。"),
        ]
        .join("\n\n");
        let modal = localized_selectable_settings_help_modal(
            i18n,
            copied_help,
            page,
            "工作流帮助",
            help,
            close.clone(),
        );
        with_settings_modal_escape(modal, close)
    } else if let Some(card) = project_handoff_modal(state, i18n, appearance) {
        let close = map(Message::WorkflowManager(WorkflowManagerMessage::ProjectDrawer(
            ProjectWorkflowDrawerEvent::Close,
        )));
        settings_modal_overlay_with_escape(page, close, card.map(map))
    } else {
        page
    }
}

fn workflow_confirmation_dialog(
    i18n: desktop_i18n::I18n,
    confirmation: &WorkflowManagerConfirmation,
) -> Element<'static, Message> {
    let mut confirm = WorkflowManagerMessage::ConfirmPendingAction;
    let (title, body, confirm_label) = match confirmation {
        WorkflowManagerConfirmation::ApplyProjectWorkflow { path, workflow_id, workflow_label } => {
            confirm = WorkflowManagerMessage::ApplyProjectWorkflow {
                path: path.clone(),
                workflow_id: workflow_id.clone(),
            };
            (
                i18n.__("应用工作流预设").to_string(),
                i18n.format(
                    "将为项目 %s 应用「%s」。网关会检查进行中的任务和已有状态是否兼容。",
                    &[path.clone().into(), workflow_label.clone().into()],
                ).expect("valid workflow display template"),
                i18n.__("确认应用"),
            )
        }
        WorkflowManagerConfirmation::ResetWorkflow { workflow_label, .. } => (
            i18n.__("确认重置生命周期").to_string(),
            i18n.format(
                "将把内置生命周期「%s」恢复到默认值，当前保存的自定义修改会被丢弃。",
                &[workflow_label.to_string().into()],
            )
            .expect("valid workflow display template"),
            i18n.__("确认重置"),
        ),
        WorkflowManagerConfirmation::DeleteWorkflow { workflow_label, .. } => (
            i18n.__("确认删除生命周期").to_string(),
            i18n.format(
                "将删除生命周期「%s」。此操作不可撤销。",
                &[workflow_label.to_string().into()],
            )
            .expect("valid workflow display template"),
            i18n.__("确认删除"),
        ),
        WorkflowManagerConfirmation::DeleteStatus { key, label, .. } => {
            let display = if label.trim().is_empty() { key.as_str() } else { label.as_str() };
            (
                i18n.__("确认删除阶段").to_string(),
                i18n.format(
                    "将从当前草稿中删除阶段「%s」(%s)。保存前可以取消编辑撤销。",
                    &[display.to_string().into(), key.to_string().into()],
                )
                .expect("valid workflow display template"),
                i18n.__("确认删除"),
            )
        }
    };
    confirm_dialog(
        title,
        body,
        confirm_label,
        i18n.__("取消"),
        Message::WorkflowManager(confirm),
        Message::WorkflowManager(WorkflowManagerMessage::CancelPendingConfirmation),
    )
}

fn workflow_manager_tabs(
    i18n: desktop_i18n::I18n,
    active_tab: WorkflowManagerTab,
) -> Element<'static, Message> {
    row![
        workflow_manager_tab_button(
            i18n.__("工作流预览"),
            WorkflowManagerTab::LifecycleDefinition,
            active_tab,
        ),
        workflow_manager_tab_button(
            i18n.__("状态库"),
            WorkflowManagerTab::StatusCatalog,
            active_tab,
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn workflow_manager_tab_button(
    label: &'static str,
    tab: WorkflowManagerTab,
    active_tab: WorkflowManagerTab,
) -> Element<'static, Message> {
    let selected = tab == active_tab;
    let style: fn(&Theme, button::Status) -> button::Style =
        if selected { primary_action_btn_style } else { rounded_action_btn_style };
    button(text(label).size(13))
        .padding([8, 12])
        .style(style)
        .on_press(Message::WorkflowManager(WorkflowManagerMessage::SelectTab(tab)))
        .into()
}

#[derive(Clone, PartialEq)]
struct CatalogSource {
    preset_id: Option<String>,
    label: String,
}

impl fmt::Display for CatalogSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

fn build_status_catalog<'a>(
    i18n: desktop_i18n::I18n,
    state: &'a WorkflowManagerState,
    theme: &Theme,
    project_path: Option<&str>,
    project: Option<&'a ProjectWorkflow>,
) -> Element<'a, Message> {
    let mut options = vec![CatalogSource {
        preset_id: None,
        label: i18n
            .__(if project_path.is_some() { "项目使用的工作流" } else { "当前工作流" })
            .to_string(),
    }];
    options.extend(state.workflows.iter().filter(|item| item.is_builtin).map(|item| {
        CatalogSource {
            preset_id: Some(item.definition.id.clone()),
            label: item.definition.label.clone(),
        }
    }));
    let selected =
        options.iter().find(|option| option.preset_id == state.catalog_preset_id).cloned();
    let workflow = match state.catalog_preset_id.as_ref() {
        Some(id) => state
            .workflows
            .iter()
            .find(|item| item.definition.id == *id)
            .map(|item| &item.definition),
        None if project_path.is_some() => project.and_then(|project| project.definition.as_ref()),
        None => state.selected_item().map(|item| &item.definition),
    };

    let mut groups = column![].spacing(16);
    if let Some(workflow) = workflow {
        for (group, rows) in status_catalog(workflow) {
            let mut section = column![settings_group_header(text(group.label(i18n)).size(15))]
                .spacing(8);
            if rows.is_empty() {
                section = section
                    .push(text(i18n.__("此组暂无状态")).size(12).style(settings_muted_text_style));
            }
            for status in rows {
                let can_edit = state.draft.is_none()
                    && state.workflows.iter().any(|item| {
                        item.definition.id == workflow.id
                            && item
                                .definition
                                .statuses
                                .iter()
                                .any(|entry| entry.key == status.status.key)
                    });
                section = section.push(build_catalog_status_row(
                    i18n,
                    status,
                    state.show_catalog_advanced,
                    can_edit,
                    theme,
                ));
            }
            groups = groups.push(section);
        }
    } else {
        groups =
            groups.push(text(i18n.__("请选择工作流")).size(13).style(settings_muted_text_style));
    }

    let mut header = column![
        row![
            settings_hover_help_label(
                i18n,
                theme,
                i18n.__("状态库"),
                text(i18n.__("状态库")).size(18),
                i18n.__(
                    "状态按任务进展分为未开始、已开始、已完成和已关闭。接手规则在工作流步骤中配置。"
                ),
            ),
            Space::new().width(Length::Fill),
            button(
                text(if state.show_catalog_advanced {
                    i18n.__("收起")
                } else {
                    i18n.__("高级")
                })
                .size(12),
            )
            .padding([7, 10])
            .style(rounded_action_btn_style)
            .on_press(Message::WorkflowManager(WorkflowManagerMessage::ToggleCatalogAdvanced)),
        ]
        .align_y(Alignment::Center)
        .spacing(8),
        row![
            settings_select(options, selected, |source| {
                Message::WorkflowManager(WorkflowManagerMessage::SelectCatalogPreset(
                    source.preset_id,
                ))
            })
            .width(Length::Fill),
            text(
                workflow
                    .filter(|_| state.catalog_preset_id.is_none())
                    .map_or("", |workflow| workflow.label.as_str()),
            )
            .size(13)
            .style(settings_muted_text_style),
        ]
        .align_y(Alignment::Center)
        .spacing(10),
    ]
    .spacing(10);
    if state.show_catalog_advanced {
        header = header.push(field_help(
            i18n,
            i18n.__("状态分组规则"),
            i18n.__("分类描述任务进度，不决定运行状态。"),
            12,
        ));
    }
    if state.draft.is_some() {
        header = header.push(
            text(i18n.__("保存或取消当前草稿后，可从状态库打开状态编辑。"))
                .size(12)
                .style(settings_muted_text_style),
        );
    }

    settings_panel(
        column![
            header,
            scrollable(
                container(groups)
                    .width(Length::Fill)
                    .padding(iced::Padding::default().right(WORKFLOW_SCROLL_RIGHT_GUTTER)),
            )
            .height(Length::Fill)
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4))),
        ]
        .spacing(14),
    )
    .height(Length::Fill)
    .into()
}

fn build_catalog_status_row<'a>(
    i18n: desktop_i18n::I18n,
    entry: StatusCatalogRow<'a>,
    advanced: bool,
    can_edit: bool,
    theme: &Theme,
) -> Element<'a, Message> {
    let status = entry.status;
    let mut name = button(text(status.label.as_str()).size(14))
        .padding([6, 10])
        .style(rounded_action_btn_style);
    if can_edit {
        name = name.on_press(Message::WorkflowManager(WorkflowManagerMessage::EditCatalogStatus {
            workflow_id: entry.workflow_id.to_string(),
            status_key: status.key.clone(),
            from_project_preview: false,
        }));
    }
    let mut title = row![name].spacing(8).align_y(Alignment::Center);
    if entry.is_builtin {
        title = title.push(settings_value_badge(i18n.__("内置")));
    }
    let description = i18n.__(entry.behavior.summary);
    let mut details = column![
        title,
        settings_hover_help_label(
            i18n,
            theme,
            description,
            text(description).size(12).style(settings_muted_text_style),
            i18n.__(entry.behavior.help),
        ),
    ]
    .spacing(4);
    if advanced {
        details = details.push(
            row![
                text(status.key.as_str()).size(12).style(settings_muted_text_style),
                text(category_label(i18n, status.role)).size(12).style(settings_muted_text_style),
            ]
            .spacing(10),
        );
    }

    settings_panel(details).into()
}

fn build_workflow_list<'a>(
    i18n: desktop_i18n::I18n,
    state: &'a WorkflowManagerState,
    project_path: Option<&'a str>,
    project: Option<&'a ProjectWorkflow>,
) -> Element<'a, Message> {
    let mut items = column![].spacing(8);
    for workflow in &state.workflows {
        let selected = (!state.show_project_workflow || project_path.is_none())
            && state.selected_workflow_id.as_deref() == Some(workflow.definition.id.as_str());
        let badge = if workflow.is_builtin { i18n.__("内置") } else { i18n.__("用户") };
        let button_style: fn(&Theme, button::Status) -> button::Style =
            if selected { primary_action_btn_style } else { rounded_action_btn_style };
        let badge = text(badge).size(11);
        let badge = if selected { badge } else { badge.style(settings_muted_text_style) };
        items = items.push(
            button(column![
                text(workflow.definition.label.as_str()).size(13),
                badge,
            ].spacing(3))
            .width(Length::Fill)
            .padding([10, 12])
            .style(button_style)
            .on_press(Message::WorkflowManager(
                WorkflowManagerMessage::SelectWorkflow(workflow.definition.id.clone()),
            )),
        );
    }

    let mut content = column![].spacing(12);
    if project_path.is_some() {
        let style: fn(&Theme, button::Status) -> button::Style = if state.show_project_workflow {
            primary_action_btn_style
        } else {
            rounded_action_btn_style
        };
        let title = project.and_then(|project| project.definition.as_ref())
            .map_or_else(|| i18n.__("正在读取…"), |workflow| workflow.label.as_str());
        let mut summary = column![text(i18n.__("项目使用的工作流")).size(13)].spacing(4);
        if let Some(error) = project.and_then(|project| project.error.as_deref()) {
            summary = summary.push(text(i18n.__(error)).size(12));
        } else {
            summary = summary.push(text(title).size(14));
        }
        content = content.push(
            button(summary)
                .width(Length::Fill)
                .padding([10, 12])
                .style(style)
                .on_press(Message::WorkflowManager(
                    WorkflowManagerMessage::ViewProjectWorkflow,
                )),
        );
    }
    settings_section_content(content
        .push(text(i18n.__("预设")).size(15))
        .push(scrollable(
            container(items)
                .width(Length::Fill)
                .padding(iced::Padding::default().right(WORKFLOW_SCROLL_RIGHT_GUTTER)),
        )
        .height(Length::Fill)
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))))
    .height(Length::Fill)
    .into()
}

fn build_editor<'a>(
    i18n: desktop_i18n::I18n,
    state: &'a WorkflowManagerState,
    project_path: Option<&'a str>,
    project: Option<&'a ProjectWorkflow>,
    theme: &Theme,
    appearance: &ComposerAppearance<'a>,
) -> Element<'a, Message> {
    if let Some(draft) = &state.draft {
        return build_draft_editor(i18n, draft, appearance);
    }

    let selected = state.selected_item();
    let show_project = state.show_project_workflow && project_path.is_some();
    let workflow = if show_project {
        project.and_then(|project| project.definition.as_ref())
    } else {
        selected.map(|item| &item.definition)
    };
    let Some(workflow) = workflow else {
        let message = if show_project {
            project.and_then(|project| project.error.as_deref()).unwrap_or("正在读取项目工作流…")
        } else {
            "请选择工作流"
        };
        return settings_section_content(text(i18n.__(message)).style(settings_muted_text_style))
            .into();
    };

    let mut controls = column![].spacing(8);
    if show_project {
        if let Some(preset) = state.workflows.iter().find(|item| item.definition.id == workflow.id)
        {
            controls = controls.push(workflow_action(
                i18n.__("查看对应预设"),
                WorkflowManagerMessage::SelectWorkflow(preset.definition.id.clone()),
                rounded_action_btn_style,
            ));
        }
    } else if let Some(selected) = selected {
        let (label, action) = if selected.is_builtin {
            (i18n.__("重置"), WorkflowManagerMessage::ResetSelected)
        } else {
            (i18n.__("删除"), WorkflowManagerMessage::DeleteSelected)
        };
        controls = controls.push(
            row![
                workflow_action(
                    i18n.__("编辑"),
                    WorkflowManagerMessage::StartEditSelected,
                    rounded_action_btn_style
                ),
                workflow_action(
                    i18n.__("复制"),
                    WorkflowManagerMessage::CopyWorkflow(workflow.id.clone()),
                    rounded_action_btn_style
                ),
                workflow_action(label, action, danger_action_btn_style),
            ]
            .spacing(8),
        );
        if let Some(path) = project_path {
            let can_apply = !state.lifecycles_loading
                && project.is_some_and(|project| {
                    !project.busy && project.error.is_none() && project.definition.is_some()
                });
            let applying =
                project.is_some_and(|project| project.busy && project.definition.is_some());
            controls = controls.push(row![
                button(text(i18n.__(if applying { "正在应用…" } else { "应用到项目" })).size(13))
                    .padding([8, 12])
                    .style(primary_action_btn_style)
                    .on_press_maybe(can_apply.then(|| Message::WorkflowManager(
                        WorkflowManagerMessage::RequestProjectWorkflow {
                            path: path.to_string(),
                            workflow_id: workflow.id.clone(),
                        },
                    ))),
                settings_hover_help_label(
                    i18n,
                    theme,
                    i18n.__("应用到项目"),
                    text(""),
                    i18n.__("例如，应用新预设后，任务看板会使用它的阶段。网关会检查现有任务，保存或复制预设本身只会修改预设列表。"),
                ),
            ].align_y(Alignment::Center).spacing(4));
        }
    }

    let mut flow = column![].spacing(12);
    let editable = state.workflows.iter().any(|item| item.definition.id == workflow.id);
    for (index, step) in workflow.steps.iter().enumerate() {
        if let Some(status) = workflow.statuses.iter().find(|status| status.key == step.status_key)
        {
            flow = flow.push(build_workflow_status_view(
                i18n,
                workflow,
                status,
                index,
                editable,
                project.filter(|_| show_project),
            ));
        }
    }

    settings_section_content(
        column![
            text(workflow.label.as_str()).size(18),
            controls,
            scrollable(
                container(flow)
                    .width(Length::Fill)
                    .padding(iced::Padding::default().right(WORKFLOW_SCROLL_RIGHT_GUTTER)),
            )
            .height(Length::Fill)
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4))),
        ]
        .spacing(12),
    )
    .height(Length::Fill)
    .into()
}

fn workflow_action(
    label: &'static str,
    action: WorkflowManagerMessage,
    style: fn(&Theme, button::Status) -> button::Style,
) -> Element<'static, Message> {
    workflow_action_button(label, style)
        .on_press(Message::WorkflowManager(action))
        .into()
}

fn workflow_action_button<'a>(
    label: &'a str,
    style: fn(&Theme, button::Status) -> button::Style,
) -> button::Button<'a, Message> {
    button(text(label).size(13))
        .padding([8, 12])
        .style(style)
}

fn build_workflow_status_view<'a>(
    i18n: desktop_i18n::I18n,
    workflow: &'a TaskWorkflow,
    status: &'a OwnedStatusDefinition,
    index: usize,
    editable: bool,
    project: Option<&ProjectWorkflow>,
) -> Element<'a, Message> {
    let title = row![
        stage_role_icon(status.role),
        text(status.label.as_str()).size(17).wrapping(text::Wrapping::WordOrGlyph),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::FillPortion(2));
    let mut actions = row![].spacing(6);
    let project_editor = project.filter(|_| handoff_editable(status));
    if let Some(project) = project_editor {
        actions = actions.push(
            workflow_action_button(i18n.__("编辑项目交接"), rounded_action_btn_style)
                .on_press_maybe((!project.busy).then(|| {
                    Message::WorkflowManager(WorkflowManagerMessage::ProjectDrawer(
                        ProjectWorkflowDrawerEvent::OpenStageModal {
                            path: project.path.clone(),
                            status_key: status.key.clone(),
                        },
                    ))
                })),
        );
    }
    if editable {
        actions = actions.push(workflow_action(
            i18n.__(if project.is_some() { "编辑预设阶段" } else { "编辑阶段" }),
            WorkflowManagerMessage::EditCatalogStatus {
                workflow_id: workflow.id.clone(),
                status_key: status.key.clone(),
                from_project_preview: project.is_some(),
            },
            rounded_action_btn_style,
        ));
    }

    let header = row![title]
        .extend((editable || project_editor.is_some()).then(|| {
            container(actions.wrap().align_x(iced::alignment::Horizontal::Right))
                .align_right(Length::FillPortion(3))
                .into()
        }))
        .spacing(10)
        .align_y(Alignment::Center);

    let handoff = &workflow.steps[index].handoff;
    let (handoff_label, assignee) = match handoff {
        StepHandoff::KeepAssignee => ("接手方式", i18n.__("保留负责人")),
        StepHandoff::Member { member_id } => ("交给成员", member_id.as_str()),
        StepHandoff::Agent { agent_id, .. } => ("交给智能体", agent_id.as_str()),
    };
    let status_for_key = |key: &str| workflow.statuses.iter().find(|status| status.key == key);
    let next = workflow.steps.get(index + 1).and_then(|step| status_for_key(&step.status_key));
    let next_label = next.map_or(i18n.__("无后续步骤"), |status| status.label.as_str());
    let mut summary = row![stage_summary_field(i18n.__(handoff_label), assignee)].spacing(14);
    let instructions_panel = if let StepHandoff::Agent {
        instructions,
        completion_status_key,
        return_status_key,
        execution,
        ..
    } = handoff
    {
        let model = match execution {
            Some(options) if options.acp_model_source == Some(AcpModelSource::CliLocal) => {
                handoff_composer::saved_native_label(i18n, handoff)
                    .unwrap_or_else(|| i18n.__("智能体原生模型").to_owned())
            }
            _ => execution
                .as_ref()
                .and_then(|options| options.model.as_deref())
                .unwrap_or_else(|| i18n.__("跟随智能体默认模型")).to_owned(),
        };
        let completion = completion_status_key.as_deref().and_then(status_for_key).or(next);
        let returned = return_status_key.as_deref().and_then(status_for_key);
        summary = summary
            .push(stage_summary_field(i18n.__("执行模型"), model))
            .push(stage_summary_field(
                i18n.__("完成后进入"),
                completion.map_or(next_label, |status| status.label.as_str()),
            ))
            .push(stage_summary_field(
                i18n.__("退回时进入"),
                returned.map_or(i18n.__("不允许退回"), |status| status.label.as_str()),
            ))
            .extend(
                (next.is_some() && next != completion)
                    .then(|| stage_summary_field(i18n.__("顺序下一步"), next_label)),
            );
        (!instructions.trim().is_empty()).then(|| {
            container(
                column![
                    text(i18n.__("工作说明")).size(12).style(settings_muted_text_style),
                    text(instructions.as_str()).size(13).wrapping(text::Wrapping::WordOrGlyph),
                ]
                .spacing(4),
            )
            .padding([9, 12])
            .width(Length::Fill)
            .style(settings_section_card_style)
            .into()
        })
    } else {
        summary = summary.push(stage_summary_field(i18n.__("顺序下一步"), next_label));
        None
    };

    settings_panel(
        column![header, settings_divider(), summary.wrap().vertical_spacing(8)]
            .extend(instructions_panel)
            .spacing(10),
    )
    .padding([12, 16])
    .into()
}

fn stage_summary_field<'a>(label: &'static str, value: impl Into<String>) -> Element<'a, Message> {
    column![
        text(label).size(12).wrapping(text::Wrapping::WordOrGlyph).style(settings_muted_text_style),
        text(value.into()).size(14).wrapping(text::Wrapping::WordOrGlyph),
    ]
    .spacing(3)
    .width(128)
    .into()
}

fn category_label(i18n: desktop_i18n::I18n, role: StatusRole) -> &'static str {
    match role {
        StatusRole::Backlog | StatusRole::Queued => i18n.__("未开始"),
        StatusRole::Done => i18n.__("已完成"),
        StatusRole::Archived => i18n.__("已关闭（工作流状态）").trim_end_matches("（工作流状态）"),
        _ => i18n.__("已开始"),
    }
}

fn build_draft_editor<'a>(
    i18n: desktop_i18n::I18n,
    draft: &'a WorkflowDraft,
    appearance: &ComposerAppearance<'a>,
) -> Element<'a, Message> {
    let active = draft.active_status();
    let mut tabs = column![].spacing(6);
    if draft.focused_status.is_none() {
        for (index, status) in draft.statuses.iter().enumerate().filter(|(_, s)| s.in_workflow) {
            let style: fn(&Theme, button::Status) -> button::Style =
                if index == active { primary_action_btn_style } else { rounded_action_btn_style };
            let label = if status.label.trim().is_empty() {
                i18n.__("步骤")
            } else {
                status.label.as_str()
            };
            let label = if status.model_ready() {
                label.to_owned()
            } else {
                format!("{label} · {}", i18n.__("未验证"))
            };
            tabs = tabs.push(
                button(text(format!("{}. {label}", index + 1)).size(13))
                    .width(Length::Fill)
                    .padding([9, 12])
                    .style(style)
                    .on_press(Message::WorkflowManager(WorkflowManagerMessage::SelectDraftStep(index))),
            );
        }
    }
    let mut panes = row![].spacing(14).height(Length::Fill);
    if draft.focused_status.is_none() {
        panes = panes.push(
            scrollable(container(tabs).width(Length::Fill).padding(
                iced::Padding::default().right(WORKFLOW_SCROLL_RIGHT_GUTTER),
            ))
            .width(180)
            .height(Length::Fill)
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4))),
        );
    }
    if let Some(status) = draft.statuses.get(active)
        && (status.in_workflow || draft.focused_status.is_some())
    {
        let panel = scrollable(
            container(build_status_row(i18n, active, status, draft, appearance))
                .width(Length::Fill)
                .padding(iced::Padding::default().right(WORKFLOW_SCROLL_RIGHT_GUTTER)),
        )
        .height(Length::Fill)
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)));
        panes = panes.push(
            iced::widget::keyed::Column::with_children([((active, draft.statuses.len()), panel.into())])
                .width(Length::Fill)
                .height(Length::Fill),
        );
    }
    let status_action = if draft.focused_status.is_some() {
        button(text(i18n.__("显示全部状态")).size(13))
            .on_press(Message::WorkflowManager(WorkflowManagerMessage::ShowAllDraftStatuses))
    } else {
        button(text(i18n.__("添加步骤")).size(13))
            .on_press(Message::WorkflowManager(WorkflowManagerMessage::AddBlankStatus))
    }
    .padding([9, 14])
    .style(rounded_action_btn_style);

    let header = row![
        text(i18n.__("步骤配置")).size(18),
        Space::new().width(Length::Fill),
        workflow_action(
            i18n.__(if draft.show_advanced { "收起" } else { "高级" }),
            WorkflowManagerMessage::ToggleDraftAdvanced,
            rounded_action_btn_style,
        ),
        workflow_action(
            i18n.__("取消"),
            WorkflowManagerMessage::CancelDraft,
            rounded_action_btn_style
        ),
        workflow_action_button(i18n.__("保存"), primary_action_btn_style)
            .on_press_maybe(draft.can_save_models().then_some(
                Message::WorkflowManager(WorkflowManagerMessage::SaveDraft)
            )),
    ]
    .align_y(Alignment::Center)
    .spacing(8);
    let mut form = column![
        settings_group_header(header),
        input_row(
            field_help(i18n, i18n.__("名称"), i18n.__("显示在项目工作流选择和管理列表中。"), 13),
            settings_text_input("Handoff Flow", &draft.label)
                .on_input(|value| {
                    Message::WorkflowManager(WorkflowManagerMessage::DraftLabelChanged(value))
                })
                .width(Length::Fill),
        ),
    ]
    .spacing(12);
    if draft.show_advanced {
        form = form.push(input_row(
            field_help(i18n, "ID", i18n.__("小写字母、数字、下划线或连字符。"), 13),
            settings_text_input("handoff_flow", &draft.id)
                .on_input(|value| {
                    Message::WorkflowManager(WorkflowManagerMessage::DraftIdChanged(value))
                })
                .width(Length::Fill),
        ));
    }
    form = form.push(input_row(
        text(i18n.__("初始步骤")).size(13),
        settings_select(
            next_options(&draft.statuses).collect::<Vec<_>>(),
            next_options(&draft.statuses).find(|option| {
                option.target_key.as_deref() == Some(draft.initial_status_key.as_str())
                    || draft.initial_status_key.is_empty()
                        && option.target_key.as_deref()
                            == draft.statuses.first().map(|status| status.key.as_str())
            }),
            |option| {
                Message::WorkflowManager(WorkflowManagerMessage::DraftInitialStatusChanged(
                    option.target_key.unwrap_or_default(),
                ))
            },
        )
        .width(Length::Fill),
    ));
    form = form.push(
        text(i18n.__(
            "智能体在任务实际进入步骤后才排队，保存工作流不会启动执行。有可用名额时开始处理。",
        ))
        .size(12)
        .style(settings_muted_text_style),
    );
    form = form
        .push(
            row![text(i18n.__("步骤")).size(15), Space::new().width(Length::Fill), status_action,]
                .align_y(Alignment::Center),
        )
        .push(panes);

    settings_section_content(form).height(Length::Fill).into()
}

pub(super) fn input_row<'a>(
    label: impl Into<Element<'a, Message>>,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    row![container(label).width(Length::Fixed(180.0)), control.into()]
        .spacing(14)
        .align_y(Alignment::Center)
        .into()
}

fn field_help(
    i18n: desktop_i18n::I18n,
    label: &'static str,
    description: &'static str,
    size: u16,
) -> Element<'static, Message> {
    settings_hover_help_label(i18n, None, label, text(label).size(size as f32), description)
        .wrap()
        .into()
}

fn build_status_row<'a>(
    i18n: desktop_i18n::I18n,
    index: usize,
    status: &'a WorkflowDraftStatus,
    draft: &'a WorkflowDraft,
    appearance: &ComposerAppearance<'a>,
) -> Element<'a, Message> {
    let mut fields = column![
        input_row(
            text(i18n.__("步骤名称")).size(13),
            settings_text_input(i18n.__("待审核"), &status.label).on_input(move |label| {
                Message::WorkflowManager(WorkflowManagerMessage::DraftStatusLabelChanged {
                    index,
                    label,
                })
            })
        ),
        input_row(
            text(i18n.__("进度分类")).size(13),
            settings_select(
                [StatusRole::Backlog, StatusRole::Custom, StatusRole::Done, StatusRole::Archived]
                    .into_iter()
                    .map(|role| CategoryOption(role, category_label(i18n, role).into()))
                    .collect::<Vec<_>>(),
                Some(CategoryOption(status.role, category_label(i18n, status.role).into())),
                move |option| Message::WorkflowManager(
                    WorkflowManagerMessage::DraftStatusCategoryChanged {
                        index,
                        category: match option.0 {
                            StatusRole::Backlog => StatusCategory::Unstarted,
                            StatusRole::Done => StatusCategory::Done,
                            StatusRole::Archived => StatusCategory::Closed,
                            _ => StatusCategory::Started,
                        }
                    }
                )
            )
            .width(Length::Fill)
        ),
    ]
    .spacing(10);
    if status.in_workflow {
        let terminal = matches!(status.role, StatusRole::Done | StatusRole::Archived);
        fields = fields.push(input_row(
            text(i18n.__("接手方式")).size(13),
            handoff_kind_picker(i18n, &status.handoff, terminal, move |handoff| {
                Message::WorkflowManager(WorkflowManagerMessage::DraftStatusHandoffChanged {
                    index,
                    handoff,
                })
            }),
        ));
        let next = draft
            .statuses
            .iter()
            .skip(index + 1)
            .find(|status| status.in_workflow)
            .map_or(i18n.__("无后续步骤"), |status| status.label.as_str());
        fields = fields.push(input_row(text(i18n.__("下一步")).size(13), text(next).size(13)));
        match &status.handoff {
            StepHandoff::KeepAssignee => {}
            StepHandoff::Member { member_id } => {
                fields = fields.push(member_picker(i18n, index, draft, member_id));
            }
            StepHandoff::Agent {
                completion_status_key,
                return_status_key,
                ..
            } => {
                let target = HandoffTarget::Draft(index);
                fields = fields.push(handoff_composer::view(
                    i18n,
                    target,
                    &status.handoff,
                    status.composer.as_ref(),
                    &draft.identities,
                    None,
                    appearance.clone(),
                ));
                for (is_return, label, selected) in [
                    (false, "完成后进入", completion_status_key),
                    (true, "退回时进入", return_status_key),
                ] {
                    fields = fields.push(input_row(
                        text(i18n.__(label)).size(13),
                        handoff_destination(
                            i18n, &draft.statuses, &status.key, is_return, selected.clone(),
                            &status.handoff, move |handoff| Message::WorkflowManager(
                                WorkflowManagerMessage::DraftStatusHandoffChanged { index, handoff },
                            ),
                        ),
                    ));
                }
            }
        }
    }
    if draft.show_advanced {
        fields = fields.push(input_row(
            text(i18n.__("状态 key")).size(13),
            settings_text_input("ready_for_qa", &status.key).on_input(move |key| {
                Message::WorkflowManager(WorkflowManagerMessage::DraftStatusKeyChanged {
                    index,
                    key,
                })
            }),
        ));
    }
    fields = fields.push(
        row![
            Space::new().width(Length::Fill),
            workflow_action(
                i18n.__(if status.enabled { "停用" } else { "启用" }),
                WorkflowManagerMessage::ToggleDraftStatusEnabled(index),
                rounded_action_btn_style
            ),
            workflow_action_button(i18n.__("上移"), rounded_action_btn_style).on_press_maybe(
                (index > 0 && draft.can_move_step(index, index - 1)).then_some(Message::WorkflowManager(
                    WorkflowManagerMessage::MoveDraftStatusUp(index)
                ))
            ),
            workflow_action_button(i18n.__("下移"), rounded_action_btn_style).on_press_maybe(
                draft.can_move_step(index, index + 1).then_some(Message::WorkflowManager(
                    WorkflowManagerMessage::MoveDraftStatusDown(index)
                ))
            ),
            workflow_action(
                i18n.__("删除"),
                WorkflowManagerMessage::RemoveDraftStatus(index),
                danger_action_btn_style
            ),
        ]
        .spacing(6),
    );
    settings_section_content(fields).into()
}

fn member_picker<'a>(
    i18n: desktop_i18n::I18n,
    index: usize,
    draft: &WorkflowDraft,
    id: &str,
) -> Element<'a, Message> {
    input_row(
        text(i18n.__("成员")).size(13),
        handoff_member(i18n, &draft.identities, id, move |handoff| {
            Message::WorkflowManager(WorkflowManagerMessage::DraftStatusHandoffChanged {
                index,
                handoff,
            })
        }),
    )
}

pub(super) fn handoff_member<'a>(
    i18n: desktop_i18n::I18n,
    identities: &[HandoffIdentity],
    id: &str,
    on_change: impl Fn(StepHandoff) -> Message + 'a,
) -> Element<'a, Message> {
    let options =
        identities.iter().filter(|identity| !identity.is_agent).cloned().collect::<Vec<_>>();
    let selected = options.iter().find(|identity| identity.id == id).cloned().or_else(|| {
        (!id.is_empty()).then(|| HandoffIdentity {
            id: id.into(),
            label: format!("{} ({id})", i18n.__("当前接手人不可用")),
            is_agent: false,
            presentation: Default::default(),
        })
    });
    settings_select(options, selected, move |identity| {
        on_change(StepHandoff::Member { member_id: identity.id })
    })
    .placeholder(i18n.__("请选择成员"))
    .width(Length::Fill)
    .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HandoffKind {
    Keep,
    Agent,
    Member,
}
impl HandoffKind {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Keep => "保留负责人",
            Self::Agent => "交给智能体",
            Self::Member => "交给成员",
        }
    }
    pub(super) fn empty(self) -> StepHandoff {
        match self {
            Self::Keep => StepHandoff::KeepAssignee,
            Self::Member => StepHandoff::Member { member_id: String::new() },
            Self::Agent => StepHandoff::Agent {
                agent_id: String::new(),
                instructions: String::new(),
                completion_status_key: None,
                return_status_key: None,
                execution: None,
            },
        }
    }
}
impl From<&StepHandoff> for HandoffKind {
    fn from(handoff: &StepHandoff) -> Self {
        match handoff {
            StepHandoff::KeepAssignee => Self::Keep,
            StepHandoff::Agent { .. } => Self::Agent,
            StepHandoff::Member { .. } => Self::Member,
        }
    }
}

pub(super) fn handoff_kind_picker<'a>(
    i18n: desktop_i18n::I18n,
    handoff: &StepHandoff,
    terminal: bool,
    on_change: impl Fn(StepHandoff) -> Message + 'a,
) -> Element<'a, Message> {
    use HandoffKind::{Agent, Keep, Member};

    let current = HandoffKind::from(handoff);
    let kinds: &[HandoffKind] = if terminal { &[Keep] } else { &[Keep, Agent, Member] };
    let option = |kind: HandoffKind| HandoffOption(kind, i18n.__(kind.label()).into());
    settings_select(kinds.iter().copied().map(option), Some(option(current)), move |mode| {
        if mode.0 == current { Message::None } else { on_change(mode.0.empty()) }
    })
    .width(Length::Fill)
    .into()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HandoffOption(HandoffKind, String);
impl fmt::Display for HandoffOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.1)
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct CategoryOption(StatusRole, String);
impl fmt::Display for CategoryOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.1)
    }
}

pub(super) fn handoff_destination<'a>(
    i18n: desktop_i18n::I18n,
    statuses: &[WorkflowDraftStatus],
    status_key: &str,
    is_return: bool,
    selected: Option<String>,
    handoff: &StepHandoff,
    on_change: impl Fn(StepHandoff) -> Message + 'a,
) -> Element<'a, Message> {
    let default = if is_return {
        i18n.__("不允许退回").to_owned()
    } else {
        statuses.iter().filter(|status| status.in_workflow)
            .skip_while(|status| status.key != status_key).nth(1)
            .filter(|status| status.enabled)
            .and_then(|status| i18n.format("下一步（%s）", &[i18n.__(&status.label).into()]).ok())
            .unwrap_or_else(|| i18n.__("无后续步骤").to_owned())
    };
    let mut options = vec![NextStatusOption { target_key: None, label: default }];
    options.extend(next_options(statuses.iter().filter(|status| {
        status.key != status_key
            && !(is_return && matches!(status.role, StatusRole::Done | StatusRole::Archived))
    })));
    let selected = NextStatusOption::selected(&options, selected, i18n);
    let handoff = handoff.clone();
    settings_select(options, Some(selected), move |option| {
        let mut handoff = handoff.clone();
        if let StepHandoff::Agent { completion_status_key, return_status_key, .. } = &mut handoff {
            let target = if is_return { return_status_key } else { completion_status_key };
            *target = option.target_key;
        }
        on_change(handoff)
    })
    .width(Length::Fill)
    .into()
}

fn next_options<'a>(
    statuses: impl IntoIterator<Item = &'a WorkflowDraftStatus>,
) -> impl Iterator<Item = NextStatusOption> {
    statuses.into_iter()
        .filter(|status| status.in_workflow && status.enabled && !status.key.trim().is_empty())
        .map(|status| NextStatusOption {
            target_key: Some(status.key.trim().into()),
            label: status.label.clone(),
        })
}
#[derive(Debug, Clone, Eq)]
struct NextStatusOption {
    target_key: Option<String>,
    label: String,
}
impl NextStatusOption {
    fn selected(options: &[Self], target_key: Option<String>, i18n: desktop_i18n::I18n) -> Self {
        options
            .iter()
            .find(|option| option.target_key == target_key)
            .cloned()
            .unwrap_or(Self { target_key, label: i18n.__("目标步骤不可用").into() })
    }
}
impl PartialEq for NextStatusOption {
    fn eq(&self, other: &Self) -> bool {
        self.target_key == other.target_key
    }
}
impl fmt::Display for NextStatusOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}
