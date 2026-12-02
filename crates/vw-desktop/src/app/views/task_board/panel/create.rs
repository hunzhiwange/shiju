use crate::app::components::system_settings::task_settings::catalog;
use crate::app::components::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_close_button, settings_divider,
    settings_error_banner, settings_modal_card, settings_modal_header, settings_muted_text_style,
    settings_segment_button_style, settings_text_editor, settings_text_input, settings_toggle,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use chrono::NaiveDate;
use desktop_assets::assets::Icon;
use desktop_task_board::board::{task_status_marker, task_title};
use desktop_task_board::creation::{Event, Field, INPUT_ID};
use desktop_task_board::panel::CREATE_TITLE_INPUT_ID;
use desktop_task_model::{TaskStatus, TaskWorkflow};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use iced::widget::{Space, button, column, container, responsive, row, scrollable, text};
use iced::{Alignment, Border, Element, Font, Length, Padding, Theme};
use vw_api_task_lifecycle::TaskLifecycleStepHandoffDto;

use super::super::detail::{discussion::with_tooltip, property_rows as ui};

#[path = "create_properties.rs"]
mod properties;

pub(super) fn view(app: &App) -> Element<'_, Message> {
    responsive(move |size| {
        let inset = if size.width >= 540.0 { 46.0 } else { 24.0 };
        let width = (size.width - inset).clamp(1.0, 840.0);
        let height = (size.height - 32.0).clamp(1.0, 660.0);
        container(content(app, width, height)).center_x(Length::Fill).center_y(Length::Fill).into()
    })
    .into()
}

fn content(app: &App, width: f32, height: f32) -> Element<'_, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let board = &app.task_board;
    let create = &board.create;
    let project = create.project_path.as_deref();
    let title =
        project.map_or_else(|| i18n.__("任务池").to_owned(), |path| project_label(app, path));
    let heading = row![
        ui::mark(Icon::FolderClosed),
        container(SingleLineLabel::new(title, 13.0).shrink()).max_width(if width >= 490.0 {
            180.0
        } else {
            100.0
        }),
        ui::mark(Icon::ChevronRight),
        text(i18n.__("新建任务"))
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
    let header = settings_modal_header(
        heading,
        row![import, settings_close_button(TaskBoardMessage::CreateTaskCancelled.into())]
            .spacing(6)
            .align_y(Alignment::Center),
    );

    let draft = &board.task_board_draft;
    let title = settings_text_input(i18n.__("任务名称"), &draft.description)
        .id(CREATE_TITLE_INPUT_ID)
        .width(Length::Fill)
        .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT })
        .on_input_maybe(
            (!create.submitting)
                .then_some(|title| TaskBoardMessage::UpdateDraftDescription(title).into()),
        );
    let description = settings_text_editor(&board.task_board_prompt_editor)
        .placeholder(i18n.__("描述（可选）"))
        .height(Length::Fixed((height - 196.0).clamp(150.0, 405.0)))
        .line_height(1.5);
    let description = if create.submitting {
        description
    } else {
        description.on_action(|action| TaskBoardMessage::PromptEditorAction(action).into())
    };
    let fields = column![title, description].spacing(12).width(Length::Fill);
    let editor = scrollable(container(fields).padding([0, 7]).width(Length::Fill))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .height(Length::Fill);
    let error = create
        .error
        .as_ref()
        .or(create.candidates_error.as_ref())
        .map(|error| container(settings_error_banner(error.clone())).padding([0, 7]).into());
    settings_modal_card(
        column![container(header).padding([0, 7]).width(Length::Fill), editor,]
            .extend(error)
            .push(container(toolbar(app, i18n)).padding([0, 7]).width(Length::Fill))
            .push(settings_divider())
            .push(container(footer(app, i18n, width)).padding([0, 7]).width(Length::Fill))
            .spacing(12)
            .height(Length::Fill),
    )
    .padding(Padding { top: 15.0, right: 15.0, bottom: 14.0, left: 15.0 })
    .width(width)
    .height(height)
    .into()
}

fn footer(app: &App, i18n: I18n, width: f32) -> Element<'_, Message> {
    let board = &app.task_board;
    let create = &board.create;
    let can_submit = !create.submitting
        && create.project_path.is_some()
        && !board.task_board_draft.description.trim().is_empty()
        && !create.candidates_loading
        && create.candidates_error.is_none()
        && create.label_request.is_none()
        && create.schedule.as_ref().is_none_or(|schedule| {
            schedule.date.is_some()
                && chrono::NaiveTime::parse_from_str(schedule.time.trim(), "%H:%M").is_ok()
        });
    let enabled = !create.submitting;
    let continued = settings_toggle(!board.task_board_close_after_create)
        .label(i18n.__("继续创建"))
        .text_size(12)
        .width(Length::Shrink);
    let continued = if enabled {
        continued.on_toggle(|value| TaskBoardMessage::ToggleCloseAfterCreate(!value).into())
    } else {
        continued
    };
    let submit = button(
        text(i18n.__(if create.submitting {
            "保存中"
        } else if board.task_board_create_submit_success {
            "保存成功"
        } else if create.schedule.is_some() {
            "创建定时任务"
        } else {
            "创建任务"
        }))
        .size(13),
    )
    .padding([8, 12])
    .style(|theme, status| {
        let mut style = primary_action_btn_style(theme, status);
        style.border = style.border.rounded(7);
        style
    })
    .on_press_maybe(can_submit.then_some(TaskBoardMessage::CreateTaskSubmitted.into()));
    let controls =
        if enabled { super::create_execution_controls(app) } else { Space::new().into() };
    let actions = row![continued, submit].spacing(10).align_y(Alignment::Center);
    if width >= 740.0 {
        row![controls, Space::new().width(Length::Fill), actions]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
    } else {
        column![controls, container(actions).align_right(Length::Fill)].spacing(8).into()
    }
}

fn toolbar(app: &App, i18n: I18n) -> Element<'_, Message> {
    let board = &app.task_board;
    let create = &board.create;
    let project = create.project_path.as_deref();
    let workflow = create.settings.as_ref().unwrap_or(&board.task_board_settings).workflow();
    let workflow = workflow.as_ref();
    let status = create
        .status
        .or_else(|| {
            let workflow = workflow?;
            workflow
                .statuses
                .iter()
                .find(|status| status.key() == workflow.initial_status_key)
                .map(|status| status.status)
        })
        .unwrap_or(TaskStatus::Pool);
    let rank =
        desktop_task_board::draft::parse_priority_or_default(&board.task_board_draft.priority, 999);
    let draft_assignee = &board.task_board_draft.assignee;
    let fixed_assignee = workflow.and_then(|workflow| {
        let definition = workflow.status_definition(status)?;
        let step = workflow.steps.iter().find(|step| step.status_key == definition.key())?;
        match &step.handoff {
            TaskLifecycleStepHandoffDto::KeepAssignee => None,
            TaskLifecycleStepHandoffDto::Member { member_id } => Some(member_id.as_str()),
            TaskLifecycleStepHandoffDto::Agent { agent_id, .. } => Some(
                app.agents_settings
                    .entries
                    .iter()
                    .find(|entry| entry.key == *agent_id)
                    .map_or(agent_id.as_str(), |entry| entry.label.as_str()),
            ),
        }
    });
    let assignee = fixed_assignee.unwrap_or(draft_assignee);
    let labels = board.task_board_draft.label_ids.as_deref().unwrap_or_default();
    let label = create.labels.iter().find(|label| labels.contains(&label.id));
    let label_summary = match label {
        Some(label) => {
            let title = if labels.len() == 1 {
                label.name.clone()
            } else {
                format!("{} +{}", label.name, labels.len() - 1)
            };
            chip_value(catalog::color_dot(ui::label_color(label), 9.0), title, false)
        }
        None => chip_value(ui::mark(Icon::Diamond), i18n.__("添加标签"), true),
    };
    let has_project = project.is_some();
    let scoped_ready =
        has_project && !create.candidates_loading && create.candidates_error.is_none();
    let status_summary = if scoped_ready {
        ui::status_value(i18n, status, workflow)
    } else {
        chip_value(ui::mark(Icon::Circle), i18n.__("状态"), true)
    };
    let status_control = picker(
        app,
        Field::Status,
        status_summary,
        236.0,
        scoped_ready && workflow.is_some(),
        || status_picker(app, i18n, status, workflow),
    );
    let priority =
        picker(app, Field::Priority, ui::priority_value(i18n, rank), 204.0, true, || {
            let input = &create.input;
            let submit = input
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|rank| (1..=99_999).contains(rank))
                .map(|rank| event(Event::PickPriority(rank)));
            ui::priority_options(i18n, rank, |priority| Some(event(Event::PickPriority(priority))))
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
                    assignee,
                    &create.input,
                    |id| Some(event(Event::PickAssignee(id)))
                ),
            ]
            .spacing(6)
            .into()
        },
    );
    let labels =
        picker(app, Field::Labels, label_summary, 260.0, scoped_ready, || label_picker(app, i18n));
    let project = picker(
        app,
        Field::Project,
        chip_value(
            ui::mark(Icon::FolderClosed),
            project
                .map_or_else(|| i18n.__("请选择项目").to_owned(), |path| project_label(app, path)),
            !has_project,
        ),
        280.0,
        true,
        || project_picker(app, i18n),
    );

    let mut fields = row![status_control, priority, people, labels, project]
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
    if create.parent_id.is_some() || create.editor == Some(Field::Parent) {
        let name = create.parent_id.as_deref().map_or_else(
            || i18n.__("设置父任务").to_owned(),
            |id| {
                create
                    .candidate_tasks
                    .iter()
                    .find(|task| task.id == id)
                    .map_or_else(|| id.to_owned(), task_title)
            },
        );
        fields = fields.push(picker(
            app,
            Field::Parent,
            chip_value(ui::mark(Icon::ArrowUp), name, false),
            328.0,
            has_project,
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
    current: TaskStatus,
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

fn project_label(app: &App, path: &str) -> String {
    desktop_workspace::basic::display_name_for_path(&app.workspace_state.recent_projects_meta, path)
}

fn project_picker(app: &App, i18n: I18n) -> Element<'_, Message> {
    let create = &app.task_board.create;
    let query = create.input.trim().to_lowercase();
    let paths = &app.workspace_state.recent_projects;
    let active = app.navigation_tabs.project_path.as_ref().filter(|path| !paths.contains(path));
    let choices = paths
        .iter()
        .chain(active)
        .filter_map(|path| {
            let label = project_label(app, path);
            (label.to_lowercase().contains(&query) || path.to_lowercase().contains(&query)).then(
                || {
                    ui::choice(
                        ui::value(ui::mark(Icon::FolderClosed), label, false),
                        create.project_path.as_ref() == Some(path),
                        Some(event(Event::PickProject(path.clone()))),
                    )
                },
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

fn label_picker(app: &App, i18n: I18n) -> Element<'_, Message> {
    let board = &app.task_board;
    let create = &board.create;
    let selected = board.task_board_draft.label_ids.as_deref().unwrap_or_default();
    let add = (create.label_request.is_none()
        && ui::can_create_label(&create.labels, &create.input))
    .then(|| event(Event::CreateLabel));
    let mut items =
        ui::label_choices(i18n, &create.labels, selected, &create.input, add.clone(), |id, _| {
            Some(event(Event::ToggleLabel(id)))
        });
    if create.label_request.is_some() {
        items = items.push(notice(i18n.__("保存中")));
    }
    column![
        search(i18n.__("查找或创建标签"), &create.input).on_submit_maybe(add),
        ui::options(items, 245.0),
        settings_divider(),
        menu_item(Icon::Sliders, i18n.__("管理任务标签"), Some(event(Event::ManageLabels))),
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
                    scoped_ready.then(|| event(Event::EditField(Some(Field::Parent))))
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
                task_status_marker(task.status),
                column![
                    SingleLineLabel::new(task_title(task), 13.0),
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
        .style(move |theme: &Theme, status| {
            let ink = theme.palette().text;
            let mut style = rounded_action_btn_style(theme, status);
            style.background = Some(
                ink.scale_alpha(match status {
                    button::Status::Pressed => 0.12,
                    button::Status::Hovered => 0.08,
                    _ if open => 0.07,
                    _ => 0.02,
                })
                .into(),
            );
            style.border = Border { color: ink.scale_alpha(0.12), width: 1.0, radius: 7.0.into() };
            style
        })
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
