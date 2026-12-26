use crate::app::components::system_settings::task_settings::catalog;
use crate::app::components::system_settings_common::{
    rounded_action_btn_style, settings_close_button, settings_divider, settings_error_banner,
    settings_modal_card, settings_modal_header, settings_muted_text_style, settings_panel_style,
    settings_segment_button_style, settings_text_input, settings_text_input_style, settings_toggle,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::project_order::ordered_projects;
use crate::app::{App, Message};
use chrono::NaiveDate;
use desktop_assets::assets::Icon;
use desktop_chat_input::input_panel::composer::Composer;
use desktop_task_board::board::{task_status_marker, task_title, task_title_color};
use desktop_task_board::creation::{CommentSource, DraftAttachment, Event, Field, INPUT_ID};
use desktop_task_board::panel::CREATE_TITLE_INPUT_ID;
use desktop_task_board::task_type;
use desktop_task_board::work_views::{TaskFlag, TaskFlagValue};
use desktop_task_model::{TaskStatus, TaskVersionField, TaskWorkflow};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{icon_svg, icons::icon_btn_svg_style};
use iced::widget::{button, column, container, responsive, row, scrollable, text};
use iced::{Alignment, Element, Font, Length, Padding, Theme};
use vw_api_task_lifecycle::TaskLifecycleStepHandoffDto;

use super::super::{
    detail::{
        attachments as detail_attachments, discussion::with_tooltip, prompt, property_rows as ui,
    },
    project::PROJECT_LIST,
    style::{muted_icon, quiet_action, toolbar_icon_button},
    title_color,
};

#[path = "create_footer.rs"]
mod footer;
#[path = "create_properties.rs"]
mod properties;

pub(super) fn view(app: &App) -> Element<'_, Message> {
    responsive(move |size| {
        let inset = if size.width >= 540.0 { 46.0 } else { 24.0 };
        let width = (size.width - inset).clamp(1.0, 940.0);
        let height = (size.height - 32.0).max(1.0);
        container(content(app, width, height)).center_x(Length::Fill).center_y(Length::Fill).into()
    })
    .into()
}

fn content(app: &App, width: f32, height: f32) -> Element<'_, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let board = &app.task_board;
    let create = &board.create;
    let preview = create.ai.as_ref().and_then(|ai| ai.preview.as_ref());
    let height = height.min(if preview.is_some() { 660.0 } else { 840.0 });
    let appearance =
        create.ai.is_some().then(|| crate::app::components::input_panel::composer_appearance(app));
    let project = create.project_path.as_deref();
    let title =
        project.map_or_else(|| i18n.__("任务池").to_owned(), |path| project_label(app, path));
    let heading = row![
        ui::project_marker(app, project, &title),
        container(SingleLineLabel::new(title, 13.0).shrink()).max_width(if width >= 490.0 {
            180.0
        } else {
            100.0
        }),
        ui::mark(Icon::ChevronRight),
        text(i18n.__(if create.comment_source.is_some() {
            "从评论创建子任务"
        } else if create.creating_subtask {
            "新建子任务"
        } else {
            "新建任务"
        }))
        .size(15)
        .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let import = button(text(i18n.__("批量导入")).size(12))
        .padding([6, 10])
        .style(|theme, status| settings_segment_button_style(theme, status, false))
        .on_press_maybe(
            (!create.submitting && app.navigation_tabs.project_path.is_some())
                .then_some(TaskBoardMessage::ToggleImportMode(true).into()),
        );
    let mut actions = row![].spacing(6).align_y(Alignment::Center);
    if !create.creating_subtask {
        actions = actions.push(import);
    }
    let header = settings_modal_header(
        heading,
        actions.push(settings_close_button(TaskBoardMessage::CreateTaskCancelled.into())),
    );

    let source_enabled = !create.submitting
        && create.ai.as_ref().is_none_or(|ai| ai.generation.is_none() && !ai.model.open);
    let draft = &board.task_board_draft;
    let title_color =
        create.title_color.map(|[red, green, blue]| iced::Color::from_rgb8(red, green, blue));
    let title = settings_text_input(i18n.__("任务名称"), &draft.description)
        .id(CREATE_TITLE_INPUT_ID)
        .width(Length::Fill)
        .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT })
        .style(move |theme, status| {
            let mut style = settings_text_input_style(theme, status);
            if let Some(color) = title_color {
                style.value = color;
            }
            style
        })
        .on_input_maybe(
            source_enabled
                .then_some(|title| TaskBoardMessage::UpdateDraftDescription(title).into()),
        );
    let color_open = create.editor == Some(Field::TitleColor);
    let color_action = title_color::control(
        i18n,
        color_open.then_some(create.input.as_str()),
        !create.submitting,
        event(Event::EditField(Some(Field::TitleColor))),
        event(Event::EditField(None)),
        |value| event(Event::Input(value)),
        |color| event(Event::SetTitleColor(color)),
    );
    let (title_row, editor, formatting) = if let Some(preview) = preview {
        let preview = super::create_ai::preview(i18n, preview, !create.submitting, color_action);
        (
            None,
            Element::from(
                scrollable(container(preview).padding([6, 12]).width(Length::Fill))
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::new().width(4).scroller_width(4),
                    ))
                    .height(Length::Fill),
            ),
            None,
        )
    } else {
        let title_row = row![title, color_action].spacing(8).align_y(Alignment::Center);
        let (description, formatting) = prompt::create_composer_editor(
            app,
            i18n.__(if create.comment_source.is_some() {
                "描述要基于这段上下文完成的工作…"
            } else {
                "描述（可选）"
            }),
            appearance.as_ref(),
        );
        (
            Some(container(title_row).padding([0, 7]).width(Length::Fill).into()),
            description,
            Some(formatting),
        )
    };
    let tree_with_schedule =
        create.schedule.is_some() && preview.is_some_and(|preview| !preview.children.is_empty());
    let error = create
        .error
        .as_deref()
        .or(create.candidates_error.as_deref())
        .or_else(|| tree_with_schedule.then(|| i18n.__("请关闭定时设置后创建任务树")))
        .map(|error| settings_error_banner(error.to_owned()));
    let source = create
        .comment_source
        .as_ref()
        .map(|source| comment_source(i18n, source, !create.submitting));
    let editor = match appearance {
        Some(appearance) => {
            let mut composer = Composer::new(editor, appearance);
            super::create_ai::configure_composer(app, i18n, &mut composer);
            composer.view().into()
        }
        None => editor,
    };
    let editor = container(editor);
    let editor = if preview.is_none() { editor.max_height(540.0) } else { editor };
    let attachments = draft_attachments(app, i18n)
        .map(|item| container(item).padding([0, 7]).width(Length::Fill).into());
    let task_fields = container(
        scrollable(toolbar(app, i18n))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .width(Length::Fill)
            .height(Length::Shrink),
    )
    .padding([0, 7])
    .max_height(height * 0.32);
    let can_submit = footer::can_submit(app);
    let card = settings_modal_card(
        column![container(header).padding([0, 7]).width(Length::Fill)]
            .extend(title_row)
            .extend(
                source
                    .into_iter()
                    .chain(error)
                    .map(|item| container(item).padding([0, 7]).width(Length::Fill).into()),
            )
            .extend(formatting.map(|toolbar| container(toolbar).padding([0, 7]).into()))
            .push(container(editor).padding([0, 7]))
            .extend(attachments)
            .push(task_fields)
            .push(settings_divider())
            .push(
                container(footer::view(app, i18n, can_submit)).padding([0, 7]).width(Length::Fill),
            )
            .spacing(12)
            .height(Length::Fill),
    )
    .padding(Padding { top: 15.0, right: 15.0, bottom: 14.0, left: 15.0 })
    .width(width)
    .height(height);
    let card = super::super::drop_zone::wrap(
        card,
        14.0,
        (!create.submitting).then_some(|path| event(Event::DropAttachment(path))),
    );
    let picker_open =
        create.ai.as_ref().is_some_and(|ai| {
            ai.model.open || ai.agent_picker.open || ai.references.picker.is_some()
        }) || create.editor.is_some()
            || board.form_prompt.toolbar_menu.is_some()
            || board.form_prompt.context_menu.menu.open;
    footer::with_submit_shortcut(
        card,
        !picker_open,
        can_submit.then(|| footer::submit_message(create)),
    )
}

fn draft_attachments<'a>(app: &'a App, i18n: I18n) -> Option<Element<'a, Message>> {
    let create = &app.task_board.create;
    let editable = !create.submitting && create.attachment_request.is_none();
    let chips = (!create.attachments.is_empty()).then(|| {
        let items =
            create.attachments.iter().map(|item| draft_attachment_chip(i18n, item, editable));
        scrollable(row(items).spacing(6).width(Length::Fill).wrap())
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .height(Length::Shrink)
    });
    let progress = create
        .attachment_upload
        .as_ref()
        .map(|upload| detail_attachments::upload_progress(upload, i18n));
    (chips.is_some() || progress.is_some()).then(|| {
        container(
            column![]
                .extend(chips.map(Element::from))
                .extend(progress)
                .spacing(8)
                .width(Length::Fill),
        )
        .max_height(88.0)
        .into()
    })
}

fn draft_attachment_chip<'a>(
    i18n: I18n,
    attachment: &'a DraftAttachment,
    editable: bool,
) -> Element<'a, Message> {
    let size = detail_attachments::transfer_size(attachment.size_bytes as f64);
    let remove = with_tooltip(
        button(icon_svg(Icon::X, 12.0).style(muted_icon))
            .padding(4)
            .style(quiet_action)
            .on_press_maybe(
                editable.then(|| event(Event::RemoveAttachment(attachment.id.clone()))),
            ),
        i18n.__("移除附件"),
    );
    container(
        row![
            icon_svg(Icon::Paperclip, 14.0).style(muted_icon),
            container(SingleLineLabel::new(attachment.name.clone(), 13.0).shrink()).max_width(196),
            text(size).size(11).style(settings_muted_text_style),
            remove,
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([4, 8])
    .style(settings_panel_style)
    .into()
}

fn comment_source(i18n: I18n, source: &CommentSource, enabled: bool) -> Element<'_, Message> {
    let hint = if source.parent_description.trim().is_empty() {
        "来自 %s 的上下文 · 1 条评论"
    } else {
        "来自 %s 的上下文 · 任务描述和 1 条评论"
    };
    let summary = i18n
        .format(hint, &[source.parent_title.as_str().into()])
        .expect("valid comment source summary");
    let author = super::super::detail::display_author(i18n, &source.author);
    let toggle = button(
        row![
            ui::mark(if source.expanded { Icon::ChevronDown } else { Icon::ChevronRight }),
            SingleLineLabel::new(format!("{summary} · {author}"), 13.0),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([7, 9])
    .style(rounded_action_btn_style)
    .on_press_maybe(enabled.then(|| event(Event::ToggleCommentSource)));
    let mut context = column![toggle].width(Length::Fill);
    if source.expanded {
        let mut excerpts = column![].spacing(6).width(Length::Fill);
        if !source.parent_description.trim().is_empty() {
            excerpts = excerpts
                .push(text(i18n.__("任务需求")).size(12).style(settings_muted_text_style))
                .push(
                    text(&source.parent_description).size(13).wrapping(text::Wrapping::WordOrGlyph),
                )
                .push(settings_divider());
        }
        excerpts = excerpts.push(text(author).size(12).style(settings_muted_text_style));
        if !source.body.trim().is_empty() {
            excerpts =
                excerpts.push(text(&source.body).size(13).wrapping(text::Wrapping::WordOrGlyph));
        }
        for value in source.links.iter().chain(&source.file_names) {
            excerpts = excerpts.push(
                text(value)
                    .size(12)
                    .style(settings_muted_text_style)
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
        }
        context = context.push(settings_divider()).push(
            container(
                scrollable(container(excerpts).padding([7, 9]).width(Length::Fill))
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::new().width(4).scroller_width(4),
                    ))
                    .height(Length::Shrink),
            )
            .max_height(124),
        );
    }
    container(context).style(settings_panel_style).into()
}

pub(super) fn execution_summary(i18n: I18n, handoff: &TaskLifecycleStepHandoffDto) -> String {
    use desktop_chat_input::input_panel::execution_model_picker::Picker;
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    match handoff {
        TaskLifecycleStepHandoffDto::KeepAssignee => i18n.__("保留负责人").into(),
        TaskLifecycleStepHandoffDto::Member { member_id } => member_id.clone(),
        TaskLifecycleStepHandoffDto::Agent { execution, .. } => {
            let default = i18n.__("跟随智能体默认模型");
            let Some(options) = execution else { return default.into() };
            if options.acp_model_source == Some(AcpModelSource::CliLocal) {
                let model = options
                    .acp_native_selection
                    .as_ref()
                    .map(|selection| Picker::saved_native_summary(selection, i18n))
                    .unwrap_or_else(|| default.into());
                format!("{} · {model}", i18n.__("智能体原生模型"))
            } else if options.model.is_some() || options.acp_model_source.is_some() {
                format!(
                    "{} · {}",
                    i18n.__("客户端模型"),
                    options.model.as_deref().unwrap_or(default)
                )
            } else {
                default.into()
            }
        }
    }
}

fn toolbar(app: &App, i18n: I18n) -> Element<'_, Message> {
    let board = &app.task_board;
    let create = &board.create;
    let project = create.project_path.as_deref();
    let workflow = create.status_workflow(&board.task_board_settings);
    let workflow = workflow.as_ref();
    let status = workflow.and_then(|workflow| create.selected_status(workflow));
    let rank =
        desktop_task_board::draft::parse_priority_or_default(&board.task_board_draft.priority, 999);
    let draft_assignee = &board.task_board_draft.assignee;
    let stage = workflow.and_then(|workflow| {
        let definition = status.filter(|status| !status.is_terminal)?;
        workflow.steps.iter().find(|step| step.status_key == definition.key())
    });
    let fixed_assignee = stage.and_then(|step| match &step.handoff {
        TaskLifecycleStepHandoffDto::KeepAssignee => None,
        TaskLifecycleStepHandoffDto::Member { member_id } => Some(member_id.as_str()),
        TaskLifecycleStepHandoffDto::Agent { agent_id, .. } => Some(
            app.agents_settings
                .entries
                .iter()
                .find(|entry| entry.key == *agent_id)
                .map_or(agent_id.as_str(), |entry| entry.label.as_str()),
        ),
    });
    let assignee = fixed_assignee.unwrap_or(draft_assignee);
    let has_project = project.is_some();
    let scoped_ready =
        has_project && !create.candidates_loading && create.candidates_error.is_none();
    let kind = board.task_board_draft.task_type;
    let kind_control =
        picker(app, Field::TaskType, ui::task_type_value(i18n, kind), 230.0, true, || {
            column![
                search(i18n.__("搜索任务类型"), &create.input),
                ui::task_type_options(i18n, Some(kind), &create.input, |kind| {
                    Some(event(Event::PickTaskType(kind)))
                }),
            ]
            .spacing(6)
            .into()
        });
    let kind_control = if create.editor == Some(Field::TaskType) {
        kind_control
    } else {
        with_tooltip(kind_control, i18n.__("任务类型"))
    };
    let status_summary = match status {
        Some(status) if has_project || create.status.is_some() => {
            ui::status_value(i18n, status.status, workflow)
        }
        _ => chip_value(ui::mark(Icon::Circle), i18n.__("状态"), true),
    };
    let status_control =
        picker(app, Field::Status, status_summary, 236.0, workflow.is_some(), || {
            status_picker(app, i18n, status.map(|status| status.status), workflow)
        });
    let priority =
        picker(app, Field::Priority, ui::priority_value(i18n, rank), 204.0, true, || {
            let input = &create.input;
            let submit = input
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|rank| (1..=99_999).contains(rank))
                .map(|rank| event(Event::PickPriority(rank)));
            ui::priority_options(i18n, Some(rank), |priority| {
                Some(event(Event::PickPriority(priority)))
            })
            .push(settings_divider())
            .push(search(i18n.__("输入数字"), input).on_submit_maybe(submit))
            .into()
        });
    let people = picker(
        app,
        Field::Assignee,
        ui::assignee_value(i18n, assignee),
        250.0,
        fixed_assignee.is_none(),
        || {
            let query = create.input.trim();
            column![
                search(i18n.__("搜索负责人"), &create.input).on_submit_maybe(
                    (!query.is_empty()).then(|| event(Event::PickAssignee(query.to_owned())))
                ),
                ui::assignee_options(
                    app,
                    &create.candidate_tasks,
                    i18n,
                    Some(assignee),
                    &create.input,
                    &[],
                    None,
                    |id| Some(event(Event::PickAssignee(id)))
                ),
            ]
            .spacing(6)
            .into()
        },
    );
    let resolution =
        task_flag_picker(app, i18n, TaskFlagValue::Resolution(create.resolution), scoped_ready);
    let archive =
        task_flag_picker(app, i18n, TaskFlagValue::Archive(create.archived), scoped_ready);
    let labels = picker(
        app,
        Field::Labels,
        catalog_summary(
            i18n.__("添加标签"),
            Icon::Diamond,
            &create.labels,
            board.task_board_draft.label_ids.as_deref(),
        ),
        260.0,
        scoped_ready,
        || catalog_picker(app, i18n, Field::Labels),
    );
    let versions = TaskVersionField::ALL.into_iter().map(|field| {
        picker(
            app,
            Field::Versions(field),
            catalog_summary(
                i18n.__(field.add_label()),
                Icon::Box,
                create.releases.iter().map(|release| &release.definition),
                board.task_board_draft.version_ids(field),
            ),
            260.0,
            scoped_ready,
            || release_picker(app, i18n, field),
        )
    });
    let modules = picker(
        app,
        Field::Modules,
        catalog_summary(
            i18n.__("添加模块"),
            Icon::Grid1x2,
            create.modules.iter().map(|module| &module.definition),
            board.task_board_draft.module_ids.as_deref(),
        ),
        260.0,
        scoped_ready,
        || catalog_picker(app, i18n, Field::Modules),
    );
    let project_name =
        project.map_or_else(|| i18n.__("请选择项目").to_owned(), |path| project_label(app, path));
    let project = picker(
        app,
        Field::Project,
        chip_value(ui::project_marker(app, project, &project_name), project_name, !has_project),
        280.0,
        !create.creating_subtask,
        || project_picker(app, i18n),
    );

    let execution =
        stage.zip(create.project_path.as_ref()).filter(|_| scoped_ready).map(|(step, path)| {
            use crate::app::views::workflow_manager::{
                ProjectWorkflowDrawerEvent, WorkflowManagerMessage,
            };
            let edit = Message::WorkflowManager(WorkflowManagerMessage::ProjectDrawer(
                ProjectWorkflowDrawerEvent::OpenStageModal {
                    path: path.clone(),
                    status_key: step.status_key.clone(),
                },
            ));
            let summary = execution_summary(i18n, &step.handoff);
            let label = format!("{} · {summary}", i18n.__("编辑项目交接"));
            let button = button(text(label).size(12).wrapping(text::Wrapping::WordOrGlyph))
                .padding([5, 8])
                .style(rounded_action_btn_style)
                .on_press_maybe(enabled(app).then_some(edit));
            Element::from(container(button).max_width(320))
        });
    let mut fields = row![project, kind_control, status_control, priority, people]
        .extend(execution)
        .push(resolution)
        .push(archive)
        .push(labels)
        .extend(versions)
        .push(modules)
        .spacing(6)
        .align_y(Alignment::Center);
    for (field, value) in
        [(Field::StartDate, &create.start_date), (Field::DueDate, &create.due_date)]
    {
        if value.is_some() || create.editor == Some(field) {
            fields = fields.push(picker(
                app,
                field,
                chip_value(
                    ui::mark(Icon::Calendar),
                    value.as_deref().unwrap_or(i18n.__(field_title(field))),
                    false,
                ),
                252.0,
                true,
                || date_picker(app, i18n, field, value.as_deref()),
            ));
        }
    }
    if let Some(parent) = &create.parent_id {
        let highest = create.highest_child_phase.get(parent).copied().unwrap_or_default();
        fields = fields.push(picker(
            app,
            Field::SubtaskPhase,
            chip_value(
                ui::mark(Icon::Signpost),
                super::super::phases::label(i18n, create.subtask_phase),
                false,
            ),
            184.0,
            scoped_ready,
            || {
                super::super::phases::options(i18n, create.subtask_phase, highest, |phase| {
                    event(Event::PickSubtaskPhase(phase))
                })
            },
        ));
    }
    if create.parent_id.is_some() || create.editor == Some(Field::Parent) {
        let name = create.parent_id.as_deref().map_or_else(
            || i18n.__("设置父任务").to_owned(),
            |id| {
                create
                    .candidate_tasks
                    .iter()
                    .chain(board.task_board_viewing_logs.as_ref())
                    .find(|task| task.id == id)
                    .map_or_else(|| id.to_owned(), task_title)
            },
        );
        fields = fields.push(picker(
            app,
            Field::Parent,
            chip_value(ui::mark(Icon::ArrowUp), name, false),
            328.0,
            has_project && !create.creating_subtask,
            || relation_picker(app, i18n, Field::Parent),
        ));
    }
    if !create.child_ids.is_empty() || create.editor == Some(Field::Children) {
        let name = if create.child_ids.is_empty() {
            i18n.__("添加子任务").to_owned()
        } else {
            format!("{} · {}", i18n.__("子任务"), create.child_ids.len())
        };
        fields = fields.push(picker(
            app,
            Field::Children,
            chip_value(ui::mark(Icon::ArrowDown), name, false),
            328.0,
            has_project,
            || relation_picker(app, i18n, Field::Children),
        ));
    }
    if let Some(schedule) = &create.schedule {
        let label =
            schedule.date.as_ref().filter(|_| !schedule.time.trim().is_empty()).map_or_else(
                || i18n.__("定时任务").to_owned(),
                |date| format!("{date} {}", schedule.time),
            );
        fields = fields.push(picker(
            app,
            Field::Schedule,
            chip_value(ui::mark(Icon::Clock), label, false),
            280.0,
            has_project,
            || schedule_picker(app, i18n),
        ));
    }
    for property in &create.properties {
        let active = create.editor == Some(Field::Custom)
            && create.property_id.as_ref() == Some(&property.id);
        let stored =
            board.task_board_draft.property_changes.get(&property.id).and_then(Option::as_ref);
        if !active && stored.is_none() {
            continue;
        }
        let label = stored.map_or_else(
            || property.name.clone(),
            |value| properties::property_caption(i18n, property, value),
        );
        let anchor = chip(
            chip_value(ui::mark(Icon::Sliders), label, false),
            active,
            enabled(app).then(|| {
                event(if active {
                    Event::EditField(None)
                } else {
                    Event::EditProperty(property.id.clone())
                })
            }),
        );
        fields = fields.push(if active {
            popup(anchor, properties::value_picker(app, i18n, property), 274.0)
        } else {
            anchor
        });
    }

    fields.push(more(app, i18n)).wrap().into()
}

fn status_picker<'a>(
    app: &'a App,
    i18n: I18n,
    current: Option<TaskStatus>,
    workflow: Option<&TaskWorkflow>,
) -> Element<'a, Message> {
    let input = &app.task_board.create.input;
    column![
        search(i18n.__("搜索状态"), input),
        ui::status_options(i18n, current, workflow, input, |status| Some(event(
            Event::PickStatus(status)
        ))),
    ]
    .spacing(6)
    .into()
}

fn task_flag_picker(
    app: &App,
    i18n: I18n,
    current: TaskFlagValue,
    available: bool,
) -> Element<'_, Message> {
    let flag = current.field();
    let marker = super::super::work_filter_scope::field_icon(flag.scope());
    let value = chip_value(ui::mark(marker), i18n.__(current.label()), false);
    let width = match flag {
        TaskFlag::Resolution => 240.0,
        TaskFlag::Archive => 172.0,
    };
    picker(app, Field::TaskFlag(flag), value, width, available, || {
        let choices = column(flag.options().iter().copied().map(|option| {
            ui::choice(
                ui::value(ui::mark(marker), i18n.__(option.label()), false),
                option == current,
                Some(event(Event::SetTaskFlag(option))),
            )
        }))
        .spacing(2);
        ui::options(choices, 360.0)
    })
}

fn project_label(app: &App, path: &str) -> String {
    desktop_workspace::basic::display_name_for_path(&app.workspace_state.recent_projects_meta, path)
}

fn project_picker(app: &App, i18n: I18n) -> Element<'_, Message> {
    let create = &app.task_board.create;
    let query = create.input.trim().to_lowercase();
    let mut projects = ordered_projects(app, PROJECT_LIST, false);
    let active = app
        .navigation_tabs
        .project_path
        .as_deref()
        .filter(|active| !projects.iter().any(|(path, _)| path == active));
    let active_label = active.map(|path| project_label(app, path));
    if let Some(project) = active.zip(active_label.as_deref()) {
        projects.push(project);
        app.project_order.sort(&mut projects, |(path, _)| path);
    }
    let order = app.project_order.order();
    let choices = projects
        .into_iter()
        .filter(|(path, label)| {
            label.to_lowercase().contains(&query) || path.to_lowercase().contains(&query)
        })
        .map(|(path, label)| {
            let value = ui::value(ui::project_marker(app, Some(path), label), label, false);
            let mut content = row![value].spacing(7).align_y(Alignment::Center);
            if order.is_some_and(|order| order.is_pinned(path)) {
                content = content.push(icon_svg(Icon::StarFill, 11.0).style(icon_btn_svg_style));
            }
            ui::choice(
                content,
                create.project_path.as_deref() == Some(path),
                Some(event(Event::PickProject(path.to_owned()))),
            )
        })
        .collect::<Vec<_>>();
    let items = if choices.is_empty() {
        column![notice(i18n.__("无匹配选项"))]
    } else {
        column(choices).spacing(2)
    };
    column![search(i18n.__("搜索项目"), &create.input), ui::options(items, 260.0)].spacing(6).into()
}

fn catalog_summary<'a, 'catalog>(
    placeholder: &str,
    icon: Icon,
    definitions: impl IntoIterator<Item = &'catalog vw_api_agent_scheduler::AgentSchedulerTaskLabelDto>,
    selected: Option<&[String]>,
) -> Element<'a, Message> {
    let ids = selected.unwrap_or_default();
    let mut chosen = definitions.into_iter().filter(|entry| ids.contains(&entry.id));
    let Some(first) = chosen.next() else {
        return chip_value(ui::mark(icon), placeholder, true);
    };
    let mut colors = row![catalog::color_dot(ui::label_color(first), 9.0)].spacing(3);
    for entry in chosen.take(3) {
        colors = colors.push(catalog::color_dot(ui::label_color(entry), 9.0));
    }
    let title = if ids.len() > 1 {
        format!("{} +{}", first.name, ids.len() - 1)
    } else {
        first.name.clone()
    };
    chip_value(colors.into(), title, false)
}

fn release_picker(app: &App, i18n: I18n, field: TaskVersionField) -> Element<'_, Message> {
    let board = &app.task_board;
    let create = &board.create;
    let definitions = create
        .releases
        .iter()
        .filter(|release| release.status == create.release_status)
        .map(|release| &release.definition);
    let can_create = crate::app::components::system_settings::task_settings::releases::can_create(
        &create.releases,
        &create.input,
    );
    let add = can_create.then(|| event(Event::CreateRelease));
    let choices = ui::label_choices(
        i18n,
        definitions,
        board.task_board_draft.version_ids(field).unwrap_or_default(),
        &create.input,
        add.clone().map(|message| ("新建发布版本", message)),
        |id, _| Some(event(Event::ToggleRelease(field, id))),
    );
    column![
        search(i18n.__("查找或创建发布版本"), &create.input).on_submit_maybe(add),
        desktop_task_board::board::release_tabs(
            i18n,
            field,
            create.release_status,
            |status| event(Event::PickReleaseStatus(status))
        ),
        ui::options(choices, 245.0),
        settings_divider(),
        menu_item(Icon::Sliders, i18n.__("管理发布版本"), Some(event(Event::ManageReleases))),
    ]
    .spacing(5)
    .into()
}

fn catalog_picker(app: &App, i18n: I18n, field: Field) -> Element<'_, Message> {
    let board = &app.task_board;
    let create = &board.create;
    let (
        definitions,
        selected,
        request,
        search_text,
        create_text,
        manage_text,
        create_event,
        manage_event,
    ) = if field == Field::Modules {
        (
            create.modules.iter().map(|module| &module.definition).collect::<Vec<_>>(),
            board.task_board_draft.module_ids.as_deref(),
            create.module_request,
            "查找或创建模块",
            "新建模块",
            "管理任务模块",
            Event::CreateModule,
            Event::ManageModules,
        )
    } else {
        (
            create.labels.iter().collect(),
            board.task_board_draft.label_ids.as_deref(),
            create.label_request,
            "查找或创建标签",
            "新建标签",
            "管理任务标签",
            Event::CreateLabel,
            Event::ManageLabels,
        )
    };
    let add = (request.is_none()
        && ui::can_create_label(definitions.iter().copied(), &create.input))
    .then(|| event(create_event));
    let mut items = ui::label_choices(
        i18n,
        definitions,
        selected.unwrap_or_default(),
        &create.input,
        add.clone().map(|message| (create_text, message)),
        |id, _| {
            Some(event(if field == Field::Modules {
                Event::ToggleModule(id)
            } else {
                Event::ToggleLabel(id)
            }))
        },
    );
    if request.is_some() {
        items = items.push(notice(i18n.__("保存中")));
    }
    column![
        search(i18n.__(search_text), &create.input).on_submit_maybe(add),
        ui::options(items, 245.0),
        settings_divider(),
        menu_item(Icon::Sliders, i18n.__(manage_text), Some(event(manage_event))),
    ]
    .spacing(5)
    .into()
}

fn field_title(field: Field) -> &'static str {
    match field {
        Field::StartDate => "开始日期",
        Field::DueDate => "截止日期",
        Field::Parent => "设置父任务",
        Field::Children => "添加子任务",
        Field::Schedule => "定时任务",
        _ => "更多",
    }
}

fn more(app: &App, i18n: I18n) -> Element<'_, Message> {
    let create = &app.task_board.create;
    let submenu = create.editor.filter(|field| matches!(field, Field::More | Field::Properties));
    let anchor = chip(
        ui::mark(Icon::DotsThreeHorizontal),
        submenu.is_some(),
        enabled(app).then(|| event(Event::EditField(submenu.is_none().then_some(Field::More)))),
    );
    match submenu {
        Some(Field::More) => {
            let has_project = create.project_path.is_some();
            let scoped_ready =
                has_project && !create.candidates_loading && create.candidates_error.is_none();
            let clear_prompt = settings_toggle(app.task_board.task_board_clear_prompt_after_create)
                .label(i18n.__("创建后自动清空提示词"))
                .text_size(12)
                .on_toggle(|checked| {
                    TaskBoardMessage::ToggleClearPromptAfterCreate(checked).into()
                });
            let items = column![
                menu_item(
                    Icon::Calendar,
                    i18n.__("设置截止日期"),
                    Some(event(Event::EditField(Some(Field::DueDate))))
                ),
                menu_item(
                    Icon::Calendar,
                    i18n.__("设置开始日期"),
                    Some(event(Event::EditField(Some(Field::StartDate))))
                ),
                menu_item(
                    Icon::ArrowUp,
                    i18n.__(field_title(Field::Parent)),
                    (scoped_ready && !create.creating_subtask)
                        .then(|| event(Event::EditField(Some(Field::Parent))))
                ),
                menu_item(
                    Icon::ArrowDown,
                    i18n.__(field_title(Field::Children)),
                    scoped_ready.then(|| event(Event::EditField(Some(Field::Children))))
                ),
                menu_item(
                    Icon::Clock,
                    i18n.__("设置定时任务"),
                    has_project.then(|| {
                        event(if create.schedule.is_some() {
                            Event::EditField(Some(Field::Schedule))
                        } else {
                            Event::ToggleSchedule(true)
                        })
                    })
                ),
                menu_item(
                    Icon::Sliders,
                    i18n.__("自定义属性"),
                    scoped_ready.then(|| event(Event::EditField(Some(Field::Properties))))
                ),
                settings_divider(),
                menu_item(
                    Icon::Gear,
                    i18n.__("管理任务属性"),
                    has_project.then(|| event(Event::ManageProperties))
                ),
                container(clear_prompt).padding([5, 9]),
            ]
            .spacing(2);
            popup(anchor, items, 236.0)
        }
        Some(Field::Properties) => popup(anchor, properties::menu(app, i18n), 246.0),
        _ => with_tooltip(anchor, i18n.__("更多")),
    }
}

fn date_picker<'a>(
    app: &'a App,
    i18n: I18n,
    field: Field,
    date: Option<&str>,
) -> Element<'a, Message> {
    let date = date.and_then(|day| day.parse::<NaiveDate>().ok());
    let empty = i18n.__(match field {
        Field::DueDate => "无截止日期",
        Field::StartDate => "无开始日期",
        _ => "请选择日期",
    });
    ui::calendar_picker(
        i18n,
        app.task_board.create.calendar_month,
        date,
        empty,
        Some(event(Event::SetDate(field, None))),
        |offset| event(Event::ShiftCalendar(offset)),
        move |date| event(Event::SetDate(field, Some(date))),
    )
}

fn schedule_picker(app: &App, i18n: I18n) -> Element<'_, Message> {
    let Some(schedule) = &app.task_board.create.schedule else {
        return menu_item(
            Icon::Clock,
            i18n.__("设置定时任务"),
            Some(event(Event::ToggleSchedule(true))),
        );
    };
    column![
        date_picker(app, i18n, Field::Schedule, schedule.date.as_deref()),
        settings_divider(),
        row![
            text(i18n.__("本地时间")).size(13),
            settings_text_input("HH:MM", &schedule.time)
                .on_input(|time| event(Event::SetScheduleTime(time))),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        menu_item(Icon::X, i18n.__("移除定时"), Some(event(Event::ToggleSchedule(false)))),
    ]
    .spacing(5)
    .into()
}

fn relation_picker(app: &App, i18n: I18n, field: Field) -> Element<'_, Message> {
    let create = &app.task_board.create;
    let query = create.input.trim();
    let parent = field == Field::Parent;
    let matches = create
        .candidate_tasks
        .iter()
        .filter(|task| {
            let (selected, excluded) = if parent {
                (create.parent_id.as_ref() == Some(&task.id), create.child_ids.contains(&task.id))
            } else {
                (create.child_ids.contains(&task.id), create.parent_id.as_ref() == Some(&task.id))
            };
            !task.archived
                && !task.deleted
                && !excluded
                && if query.is_empty() {
                    selected
                } else {
                    desktop_task_board::work_views::task_matches_search(task, query)
                }
        })
        .collect::<Vec<_>>();
    let pick = |id: &str| {
        event(if parent {
            Event::SetParent(Some(id.to_owned()))
        } else {
            Event::ToggleChild(id.to_owned())
        })
    };
    let choices = matches.iter().map(|task| {
        let selected = if parent {
            create.parent_id.as_ref() == Some(&task.id)
        } else {
            create.child_ids.contains(&task.id)
        };
        ui::choice(
            row![
                task_type::marker(i18n, task.task_type),
                task_status_marker(task.status),
                column![
                    SingleLineLabel::new(task_title(task), 13.0)
                        .color_maybe(task_title_color(task)),
                    container(SingleLineLabel::new(task.id.clone(), 10.0)).style(
                        |theme: &Theme| {
                            container::Style::default()
                                .color(theme.palette().text.scale_alpha(0.62))
                        }
                    ),
                ]
                .spacing(2)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            selected,
            Some(pick(&task.id)),
        )
    });
    let mut items = column![].spacing(2);
    if parent && create.parent_id.is_some() {
        items = items.push(menu_item(
            Icon::X,
            i18n.__("清除父任务"),
            Some(event(Event::SetParent(None))),
        ));
    }
    if create.candidates_loading {
        items = items.push(notice(i18n.__("加载中")));
    } else if let Some(error) = &create.candidates_error {
        items = items.push(notice(error));
    } else if matches.is_empty() {
        items = items.push(notice(i18n.__(if query.is_empty() {
            "请输入查找关键字"
        } else {
            "无匹配选项"
        })));
    } else {
        items = items.extend(choices);
    }
    let submit =
        (!query.is_empty() && !create.candidates_loading && create.candidates_error.is_none())
            .then(|| matches.first().map(|task| pick(&task.id)))
            .flatten();
    let mut body = column![
        text(i18n.__(field_title(field)))
            .size(13)
            .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }),
        search(i18n.__("搜索任务名称或编号…"), &create.input).on_submit_maybe(submit),
        ui::options(items, 260.0),
    ]
    .spacing(6);
    if !parent {
        body = body.push(settings_divider()).push(menu_item(
            Icon::Check,
            i18n.__("完成"),
            Some(event(Event::EditField(None))),
        ));
    }
    body.into()
}

fn event(value: Event) -> Message {
    TaskBoardMessage::Creation(value).into()
}

fn enabled(app: &App) -> bool {
    !app.task_board.create.submitting
}

fn picker<'a>(
    app: &'a App,
    field: Field,
    value: Element<'a, Message>,
    width: f32,
    available: bool,
    body: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let open = app.task_board.create.editor == Some(field);
    let anchor = chip(
        value,
        open,
        (available && enabled(app)).then(|| event(Event::EditField((!open).then_some(field)))),
    );
    if open { popup(anchor, body(), width) } else { anchor }
}

fn chip_value<'a>(
    icon: Element<'a, Message>,
    label: impl Into<String>,
    placeholder: bool,
) -> Element<'a, Message> {
    let label = container(SingleLineLabel::new(label.into(), 13.0).shrink()).max_width(126.0);
    row![
        icon,
        label.style(move |theme| {
            if placeholder {
                container::Style::default().color(theme.palette().text.scale_alpha(0.73))
            } else {
                container::Style::default()
            }
        }),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

fn chip<'a>(
    value: Element<'a, Message>,
    open: bool,
    message: Option<Message>,
) -> Element<'a, Message> {
    button(container(value).center_y(Length::Fill).max_width(166))
        .padding([5, 8])
        .height(30)
        .style(move |theme, status| toolbar_icon_button(theme, status, open))
        .on_press_maybe(message)
        .into()
}

fn popup<'a>(
    anchor: Element<'a, Message>,
    body: impl Into<Element<'a, Message>>,
    width: f32,
) -> Element<'a, Message> {
    ui::picker_popup(anchor, body, width, event(Event::EditField(None)), true)
}

fn search<'a>(placeholder: &str, value: &str) -> iced::widget::TextInput<'a, Message> {
    settings_text_input(placeholder, value)
        .id(INPUT_ID)
        .on_input(|input| event(Event::Input(input)))
        .width(Length::Fill)
}

fn menu_item<'a>(icon: Icon, label: &str, action: Option<Message>) -> Element<'a, Message> {
    ui::choice(ui::value(ui::mark(icon), label, false), false, action)
}

fn notice<'a>(label: &str) -> Element<'a, Message> {
    container(text(label.to_owned()).size(12).style(settings_muted_text_style))
        .padding([7, 9])
        .into()
}
