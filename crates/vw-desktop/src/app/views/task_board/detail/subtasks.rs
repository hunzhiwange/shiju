use super::{
    TextBlock, custom_properties, discussion, event as detail_event, heading, icon, muted,
    property_rows as ui, quiet_action, surface, toolbar,
};
use crate::app::components::system_settings_common::{
    icon_svg, rounded_action_btn_style, settings_divider, settings_modal_card, settings_text_input,
    settings_toggle,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::board::{
    full_task_title, task_status_marker, task_title, task_title_color,
};
use desktop_task_board::detail::subtasks::{
    Column, Event, Menu, archived_child_of, editable, shared,
};
use desktop_task_board::detail::{Event as DetailEvent, PROPERTY_INPUT_ID};
use desktop_task_board::task_type;
use desktop_task_board::work_views::{TaskFlag, TaskFlagValue, WorkPriorityLevel};
use desktop_task_model::{StatusRole, Task, TaskStatus, TaskVersionField, TaskWorkflow};
use desktop_ui_controls::overlays::SideOverlay;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    danger_action_btn_style, panels::settings_modal_overlay_with_escape, settings_checkbox_style,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{
    Row, Space, TextInput, button, checkbox, column, container, mouse_area, responsive, row, stack,
    text, tooltip,
};
use iced::{Alignment, Color, Element, Length};
use std::collections::HashMap;
use std::time::Duration;
use vw_api_agent_scheduler::AgentSchedulerSubtaskChange as Change;

fn event(action: Event) -> Message {
    detail_event(DetailEvent::Subtasks(action))
}

fn show(menu: Menu) -> Message {
    event(Event::Show(Some(menu)))
}

fn apply(change: Change) -> Message {
    event(Event::Apply(change))
}

pub(super) fn view<'a>(
    app: &'a App,
    i18n: I18n,
    task: &Task,
    ids: &[String],
    workflow: Option<&TaskWorkflow>,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let detail = &board.detail;
    let state = &detail.subtasks;
    let enabled = editable(task) && !detail.write_pending();
    let mut children = ids
        .iter()
        .map(|id| (id, board.task_board_tasks.iter().find(|task| task.id == *id)))
        .chain(
            board
                .task_board_tasks
                .iter()
                .filter(|child| {
                    archived_child_of(child, &task.id, &board.task_parent_ids)
                        && !ids.contains(&child.id)
                })
                .map(|child| (&child.id, Some(child))),
        )
        .collect::<Vec<_>>();
    children.sort_by_key(|(id, child)| {
        let phase = board.task_subtask_phases.get(id.as_str()).copied();
        (child.is_some_and(|child| child.archived), phase.is_none(), phase)
    });
    let selected = children
        .iter()
        .filter_map(|(_, task)| {
            task.filter(|task| !task.deleted && state.selected.contains(&task.id))
        })
        .collect::<Vec<_>>();
    let selectable =
        children.iter().filter(|(_, task)| task.is_some_and(|task| !task.deleted)).count();
    let done = children
        .iter()
        .filter(|(_, task)| task.is_some_and(|task| editable(task) && completed(task, workflow)))
        .count();
    let collapse = button(
        row![
            icon(if state.collapsed { Icon::ChevronRight } else { Icon::ChevronDown }),
            heading(i18n.__("子任务"), 15),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .style(quiet_action)
    .padding([4, 5])
    .on_press_maybe((!children.is_empty()).then(|| event(Event::ToggleCollapsed)));
    let mut header =
        row![collapse, progress_badge(done, ids.len())].spacing(5).align_y(Alignment::Center);
    if !state.collapsed && selectable > 0 {
        header = header.push(discussion::with_tooltip(
            selection_checkbox(
                selected.len() == selectable,
                state.hovered || !selected.is_empty(),
                enabled.then(|| event(Event::ToggleAll)),
            ),
            i18n.__("全选子任务"),
        ));
    }
    let display_open = state.menu == Some(Menu::Display);
    let display = header_action(
        Icon::Sliders,
        i18n.__("显示设置"),
        display_open,
        (!detail.write_pending())
            .then(|| event(Event::Show((!display_open).then_some(Menu::Display)))),
    );
    let display = if display_open {
        ui::picker_popup(
            display,
            display_options(app, i18n),
            236.0,
            event(Event::Show(None)),
            false,
        )
    } else {
        display
    };
    let add = enabled.then(|| detail_event(DetailEvent::CreateSubtask));
    let add = if ids.is_empty() {
        button(
            row![icon(Icon::Plus), text(i18n.__("添加子任务")).size(13)]
                .spacing(5)
                .align_y(Alignment::Center),
        )
        .padding([5, 6])
        .style(quiet_action)
        .on_press_maybe(add)
        .into()
    } else {
        header_action(Icon::Plus, i18n.__("添加子任务"), false, add)
    };
    header = header.push(Space::new().width(Length::Fill)).push(display).push(add);
    let mut section = column![header].spacing(8).width(Length::Fill);
    if state.collapsed || children.is_empty() {
        return hover_section(section);
    }
    if !selected.is_empty() {
        section = section.push(batch_bar(app, i18n, &selected, workflow, enabled));
    }
    let display = &board.subtask_display;
    let show_priority = display.visible(&Column::Priority);
    let show_task_type = display.visible(&Column::TaskType);
    let show_identifier = display.visible(&Column::Identifier);
    let show_due_date = display.visible(&Column::DueDate);
    let show_assignee = display.visible(&Column::Assignee);
    let mut child_progress = HashMap::<&str, (usize, usize)>::new();
    if display.visible(&Column::ChildProgress) {
        for task in board.task_board_tasks.iter().filter(|task| editable(task)) {
            if let Some(parent) = board.task_parent_ids.get(&task.id) {
                let (done, total) = child_progress.entry(parent).or_default();
                *total += 1;
                *done += usize::from(completed(task, workflow));
            }
        }
    }
    let has_phased_children = children.iter().any(|(id, task)| {
        !task.is_some_and(|task| task.archived)
            && board.task_subtask_phases.contains_key(id.as_str())
    });
    let mut rows = column![].width(Length::Fill);
    let text_selection = TextBlock::default();
    let mut previous_group = None;
    for (id, task) in children {
        let archived = task.is_some_and(|task| task.archived);
        let phase = board.task_subtask_phases.get(id.as_str()).copied();
        let group = (archived, phase);
        if previous_group.is_some() {
            rows = rows.push(settings_divider());
        }
        if previous_group != Some(group) && (archived || has_phased_children) {
            let label = if archived {
                i18n.__("已归档").to_owned()
            } else {
                super::super::phases::label(i18n, phase)
            };
            rows = rows
                .push(
                    container(text_selection.row().muted(label, 12.0, Length::Shrink))
                        .width(Length::Fill)
                        .padding([6, 11])
                        .style(|theme: &iced::Theme| {
                            container::Style::default()
                                .background(theme.palette().text.scale_alpha(0.035))
                        }),
                )
                .push(settings_divider());
        }
        previous_group = Some(group);
        let hovered = state.hovered_row.as_ref() == Some(id);
        let checked = state.selected.contains(id);
        let selectable = enabled && task.is_some_and(|task| !task.deleted);
        let show_checkbox = checked || (hovered && selectable);
        let priority = task.filter(|_| show_priority && !show_checkbox).map_or_else(
            || Space::new().into(),
            |task| {
                super::super::work_filter_picker::priority_marker(WorkPriorityLevel::for_priority(
                    task.priority,
                ))
            },
        );
        let selection = stack![
            container(priority).center(18),
            container(selection_checkbox(
                checked,
                show_checkbox,
                selectable.then(|| event(Event::Toggle(id.clone()))),
            ))
            .center(18),
        ];
        let mut content = row![].spacing(8).align_y(Alignment::Center);
        let text_row = text_selection.row();
        if let Some(task) = task {
            if show_task_type {
                content = content.push(task_type::marker(i18n, task.task_type));
            }
            content = content.push(task_status_marker(task.status));
        }
        if show_identifier && task.is_some() {
            content = content.push(
                container(text_row.single_line(SingleLineLabel::new(id.clone(), 12.0).shrink()))
                    .max_width(104)
                    .style(|theme| container::Style {
                        text_color: super::settings_muted_text_style(theme).color,
                        ..Default::default()
                    }),
            );
        }
        let title = task.map_or(id.as_str(), full_task_title).to_owned();
        let title_display = text_row.single_line(
            SingleLineLabel::new(title.clone(), 14.0).color_maybe(task.and_then(task_title_color)),
        );
        let blocked_phase = board.blocked_subtask_phases.get(id.as_str()).copied();
        let progress = child_progress.get(id.as_str()).copied();
        content = content.push(
            responsive(move |size| {
                let title_preview =
                    container(text(title.clone()).size(13).wrapping(text::Wrapping::WordOrGlyph))
                        .max_width(380);
                let title = tooltip(title_display.clone(), title_preview, tooltip::Position::Top)
                    .delay(Duration::from_millis(400))
                    .gap(6)
                    .padding(8)
                    .style(tooltip_dark_style);
                let badges = subtask_badges(app, i18n, task, blocked_phase, progress);
                row![title, container(badges).max_width(size.width * 0.6).clip(true)]
                    .spacing(5)
                    .align_y(Alignment::Center)
                    .into()
            })
            .height(Length::Shrink),
        );
        if let Some(task) = task {
            if let Some(date) = task.due_date.as_deref().filter(|_| show_due_date) {
                content = content.push(
                    row![
                        icon(Icon::Calendar),
                        container(text_row.single_line(
                            SingleLineLabel::new(ui::date_label(i18n, date), 12.0).shrink()
                        ))
                        .max_width(96)
                        .style(|theme| container::Style {
                            text_color: super::settings_muted_text_style(theme).color,
                            ..Default::default()
                        }),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }
        }
        let open =
            (!detail.write_pending()).then(|| detail_event(DetailEvent::OpenRelated(id.clone())));
        let assignee = task
            .filter(|_| show_assignee)
            .map(|task| assignee_control(app, i18n, task, enabled && editable(task)));
        rows = rows.push(
            mouse_area(
                container(
                    row![
                        selection,
                        button(content)
                            .width(Length::Fill)
                            .padding([6, 8])
                            .style(|theme, status| {
                                let mut style = quiet_action(theme, status);
                                if status != button::Status::Pressed {
                                    style.background = None;
                                }
                                style
                            })
                            .on_press_maybe(open),
                    ]
                    .extend(assignee)
                    .spacing(2)
                    .align_y(Alignment::Center),
                )
                .padding([2, 7])
                .width(Length::Fill)
                .style(move |theme: &iced::Theme| {
                    let alpha = if hovered {
                        0.045
                    } else if checked {
                        0.028
                    } else {
                        0.0
                    };
                    container::Style::default()
                        .background(theme.palette().text.scale_alpha(alpha))
                        .border(iced::border::rounded(6))
                }),
            )
            .on_enter(event(Event::HoverRow(id.clone(), true)))
            .on_exit(event(Event::HoverRow(id.clone(), false))),
        );
    }
    hover_section(
        section.push(text_selection.view(i18n, container(rows).width(Length::Fill).style(surface))),
    )
}

fn subtask_badges<'a>(
    app: &'a App,
    i18n: I18n,
    task: Option<&Task>,
    blocked_phase: Option<u16>,
    progress: Option<(usize, usize)>,
) -> Row<'a, Message> {
    let mut badges = row![].spacing(5).align_y(Alignment::Center);
    if let Some(phase) = blocked_phase {
        badges = badges
            .push(muted(super::super::phases::waiting(i18n, phase)).wrapping(text::Wrapping::None));
    }
    let Some(task) = task else { return badges };
    let board = &app.task_board;
    let display = &board.subtask_display;
    for (flag, column) in
        [(TaskFlag::Resolution, Column::Resolution), (TaskFlag::Archive, Column::Archive)]
    {
        if display.visible(&column) {
            badges = badges.push(desktop_task_board::board::task_flag_badge(i18n, flag, task));
        }
    }
    let releases = board.task_releases.iter().map(|release| &release.definition);
    let labels = board.task_labels.iter().filter(|label| task.label_ids.contains(&label.id));
    let affected =
        releases.clone().filter(|release| task.affected_version_ids.contains(&release.id));
    let releases = releases.filter(|release| task.release_ids.contains(&release.id));
    let modules = board
        .task_modules
        .iter()
        .map(|module| &module.definition)
        .filter(|module| task.module_ids.contains(&module.id));
    for definitions in [
        display.visible(&Column::Labels).then(|| labels.collect::<Vec<_>>()),
        display.visible(&Column::AffectedVersions).then(|| affected.collect()),
        display.visible(&Column::Releases).then(|| releases.collect()),
        display.visible(&Column::Modules).then(|| modules.collect()),
    ]
    .into_iter()
    .flatten()
    {
        let mut matching = definitions.into_iter();
        for definition in matching.by_ref().take(2) {
            badges = badges.push(row_badge(
                crate::app::components::system_settings::task_settings::catalog::color_dot(
                    ui::label_color(definition),
                    8.0,
                ),
                definition.name.clone(),
            ));
        }
        let more = matching.count();
        if more > 0 {
            badges = badges.push(muted(format!("+{more}")).wrapping(text::Wrapping::None));
        }
    }
    for property in &board.task_properties {
        if property.archived || !display.visible(&Column::Custom(property.id.clone())) {
            continue;
        }
        if let Some(value) = task.properties.get(&property.id) {
            let label = super::super::properties::value_label(i18n, Some(property), value);
            let name = label.lines().next().unwrap_or_default().trim();
            if !name.is_empty() {
                let glyph =
                    crate::app::components::system_settings::task_settings::properties::property_icon(
                        property.icon,
                    );
                badges = badges.push(row_badge(ui::mark(glyph), name.to_owned()));
            }
        }
    }
    if let Some((done, total)) = progress {
        badges = badges.push(progress_badge(done, total));
    }
    badges
}

fn assignee_control<'a>(
    app: &'a App,
    i18n: I18n,
    task: &Task,
    enabled: bool,
) -> Element<'a, Message> {
    let menu = Menu::RowAssignee(task.id.clone());
    let open = app.task_board.detail.subtasks.menu.as_ref() == Some(&menu);
    let anchor = button(container(ui::assignee_avatar(app, i18n, &task.assignee)).center(22))
        .padding(4)
        .style(move |theme, status| {
            let mut style = quiet_action(theme, status);
            if open && status == button::Status::Active {
                style.background = Some(theme.palette().text.scale_alpha(0.07).into());
            }
            style
        })
        .on_press_maybe(enabled.then(|| event(Event::Show((!open).then_some(menu)))));
    if open {
        ui::picker_popup(
            anchor.into(),
            assignee_choices(app, i18n, Some(&task.assignee), |assignee| {
                event(Event::Assign { task_id: task.id.clone(), assignee })
            }),
            258.0,
            event(Event::Show(None)),
            false,
        )
    } else {
        discussion::with_tooltip(anchor, i18n.__("分配给…"))
    }
}

fn assignee_choices<'a>(
    app: &App,
    i18n: I18n,
    current: Option<&str>,
    on_pick: impl Fn(String) -> Message,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let input = &board.detail.input;
    column![
        ui::assignee_search(i18n, input)
            .on_input(|value| event(Event::Input(value)))
            .on_submit_maybe((!input.trim().is_empty()).then(|| on_pick(input.trim().to_owned()))),
        settings_divider(),
        ui::assignee_options(
            app,
            &board.task_board_tasks,
            i18n,
            current,
            input,
            &board.recent_assignees,
            board.work_viewer_id.as_deref(),
            |assignee| Some(on_pick(assignee)),
        ),
    ]
    .spacing(5)
    .into()
}

fn hover_section<'a>(section: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    mouse_area(section)
        .on_enter(event(Event::HoverSection(true)))
        .on_exit(event(Event::HoverSection(false)))
        .into()
}

fn selection_checkbox<'a>(
    checked: bool,
    visible: bool,
    message: Option<Message>,
) -> Element<'a, Message> {
    checkbox(checked)
        .size(15)
        .style(move |theme, status| {
            let mut style = settings_checkbox_style(theme, status);
            if visible {
                style.border.radius = 3.0.into();
            } else {
                style.background = Color::TRANSPARENT.into();
                style.border = iced::Border::default();
                style.icon_color = Color::TRANSPARENT;
            }
            style
        })
        .on_toggle_maybe(message.map(|message| move |_| message.clone()))
        .into()
}

fn icon_action(
    glyph: Icon,
    label: &'static str,
    message: Option<Message>,
) -> Element<'static, Message> {
    discussion::with_tooltip(
        button(icon(glyph)).padding(6).style(quiet_action).on_press_maybe(message),
        label,
    )
}

fn header_action(
    glyph: Icon,
    label: &'static str,
    open: bool,
    message: Option<Message>,
) -> Element<'static, Message> {
    let control = button(icon(glyph))
        .padding(6)
        .style(move |theme, status| {
            let mut style = quiet_action(theme, status);
            if open && status == button::Status::Active {
                style.background = Some(theme.palette().text.scale_alpha(0.07).into());
            }
            style
        })
        .on_press_maybe(message);
    if open {
        control.into()
    } else {
        discussion::with_tooltip_at(control, label, tooltip::Position::Bottom)
    }
}

pub(super) fn completed(task: &Task, workflow: Option<&TaskWorkflow>) -> bool {
    task.status == TaskStatus::Completed
        || workflow.and_then(|workflow| workflow.status_role(task.status)) == Some(StatusRole::Done)
}

pub(super) fn progress_badge(done: usize, total: usize) -> Element<'static, Message> {
    row_badge(
        icon(if total > 0 && done == total { Icon::Check } else { Icon::Circle }),
        format!("{done}/{total}"),
    )
}

fn row_badge<'a>(marker: impl Into<Element<'a, Message>>, label: String) -> Element<'a, Message> {
    let marker: Element<'a, Message> = marker.into();
    container(
        row![marker, container(SingleLineLabel::new(label, 11.0).shrink()).max_width(102),]
            .spacing(4)
            .align_y(Alignment::Center),
    )
    .padding([2, 5])
    .style(|theme: &iced::Theme| {
        container::Style::default()
            .color(theme.palette().text.scale_alpha(0.72))
            .background(theme.palette().text.scale_alpha(0.05))
            .border(iced::border::rounded(9))
    })
    .into()
}

fn display_options<'a>(app: &App, i18n: I18n) -> Element<'a, Message> {
    let board = &app.task_board;
    let columns = Column::BUILTIN
        .into_iter()
        .map(|(column, label)| (column, i18n.__(label).to_owned()))
        .chain(
            board
                .task_properties
                .iter()
                .filter(|property| !property.archived)
                .map(|property| (Column::Custom(property.id.clone()), property.name.clone())),
        );
    let items = column(columns.map(|(field, label)| {
        let checked = board.subtask_display.visible(&field);
        let switch = field.clone();
        mouse_area(
            row![
                SingleLineLabel::new(label, 13.0),
                settings_toggle(checked)
                    .size(16)
                    .width(Length::Shrink)
                    .on_toggle(move |visible| event(Event::Display(switch.clone(), visible))),
            ]
            .spacing(10)
            .padding([5, 4])
            .align_y(Alignment::Center),
        )
        .on_press(event(Event::Display(field, !checked)))
        .into()
    }))
    .spacing(1);
    ui::options(items, 420.0)
}

fn batch_bar<'a>(
    app: &'a App,
    i18n: I18n,
    selected: &[&'a Task],
    workflow: Option<&TaskWorkflow>,
    enabled: bool,
) -> Element<'a, Message> {
    let detail = &app.task_board.detail;
    let editable_selection =
        selected.iter().copied().filter(|task| editable(task)).collect::<Vec<_>>();
    let mut bar = row![
        heading(number_label(i18n, "已选择 %s 个", selected.len()), 13),
        icon_action(Icon::X, i18n.__("取消选择"), enabled.then(|| event(Event::Clear))),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    for (label, menu, width) in [
        ("任务类型", Menu::TaskType, 230.0),
        ("状态", Menu::Status, 238.0),
        ("优先级", Menu::Priority, 185.0),
        ("负责人", Menu::Assignee, 250.0),
        ("解决方式", Menu::Flag(TaskFlag::Resolution), 230.0),
        ("是否归档", Menu::Flag(TaskFlag::Archive), 160.0),
        ("标签", Menu::Labels, 233.0),
        (TaskVersionField::Affected.label(), Menu::Versions(TaskVersionField::Affected), 248.0),
        (TaskVersionField::Release.label(), Menu::Versions(TaskVersionField::Release), 248.0),
        ("模块", Menu::Modules, 233.0),
        ("截止日期", Menu::DueDate, 247.0),
        ("更多操作", Menu::More, 201.0),
    ] {
        let targets =
            if matches!(menu, Menu::Flag(_)) { selected } else { editable_selection.as_slice() };
        let menu_enabled =
            enabled && !targets.is_empty() && (menu != Menu::Status || workflow.is_some());
        let active = detail.subtasks.menu.as_ref();
        let open = menu_enabled
            && (active == Some(&menu)
                || menu == Menu::More
                    && matches!(
                        active,
                        Some(
                            Menu::StartDate
                                | Menu::StartCalendar
                                | Menu::Parent
                                | Menu::Properties
                                | Menu::Property(_)
                        )
                    ));
        let content: Element<'a, Message> = if menu == Menu::More {
            container(icon_svg(Icon::DotsThreeHorizontal, 14.0).style(
                move |theme: &iced::Theme, _| iced::widget::svg::Style {
                    color: Some(if menu_enabled {
                        theme.palette().text
                    } else {
                        theme.palette().text.scale_alpha(0.55)
                    }),
                },
            ))
            .center_x(14)
            .center_y(17)
            .into()
        } else {
            text(i18n.__(label)).size(13).into()
        };
        let trigger = button(content)
            .style(move |theme, status| {
                let mut style = quiet_action(theme, status);
                if open && status == button::Status::Active {
                    style.background = Some(theme.palette().text.scale_alpha(0.07).into());
                }
                style
            })
            .padding([5, 8])
            .on_press_maybe(
                menu_enabled
                    .then(|| if open { event(Event::Show(None)) } else { show(menu.clone()) }),
            )
            .into();
        let control = if open {
            ui::picker_popup(
                trigger,
                choices(app, i18n, targets, workflow, menu),
                width,
                event(Event::Show(None)),
                matches!(
                    active,
                    Some(
                        Menu::Labels
                            | Menu::Versions(_)
                            | Menu::Modules
                            | Menu::More
                            | Menu::StartDate
                            | Menu::StartCalendar
                            | Menu::Parent
                            | Menu::Properties
                            | Menu::Property(_)
                    )
                ),
            )
        } else if menu == Menu::More {
            discussion::with_tooltip(trigger, i18n.__(label))
        } else {
            trigger
        };
        bar = bar.push(control);
    }
    container(bar.wrap()).padding([5, 8]).style(surface).into()
}

fn search<'a>(label: &str, query: &str) -> iced::widget::TextInput<'a, Message> {
    settings_text_input(label, query)
        .id(PROPERTY_INPUT_ID)
        .width(Length::Fill)
        .on_input(|value| event(Event::Input(value)))
}

fn choices<'a>(
    app: &'a App,
    i18n: I18n,
    selected: &[&'a Task],
    workflow: Option<&TaskWorkflow>,
    menu: Menu,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let state = &board.detail;
    let input = &state.input;
    match menu {
        Menu::TaskType => column![
            search(i18n.__("搜索任务类型"), input),
            ui::task_type_options(
                i18n,
                shared(selected, |task| task.task_type),
                input,
                |task_type| { Some(apply(Change::TaskType { task_type })) }
            ),
        ]
        .spacing(5)
        .into(),
        Menu::Status => column![
            search(i18n.__("搜索状态"), input),
            ui::status_options(
                i18n,
                shared(selected, |task| task.status),
                workflow,
                input,
                |status| {
                    workflow.and_then(|workflow| workflow.status_definition(status)).map(
                        |definition| {
                            apply(Change::Status { status_key: definition.key.to_owned() })
                        },
                    )
                }
            ),
        ]
        .spacing(5)
        .into(),
        Menu::Priority => {
            ui::priority_options(i18n, shared(selected, |task| task.priority), |priority| {
                Some(apply(Change::Priority { priority }))
            })
            .into()
        }
        Menu::Assignee => assignee_choices(
            app,
            i18n,
            shared(selected, |task| task.assignee.as_str()),
            |assignee| apply(Change::Assignee { assignee }),
        ),
        Menu::Flag(flag) => {
            let common = shared(selected, |task| flag.value(task));
            let items = column(flag.options().iter().copied().map(|value| {
                let change = match value {
                    TaskFlagValue::Resolution(resolution) => Change::Resolution { resolution },
                    TaskFlagValue::Archive(true) => Change::Archive,
                    TaskFlagValue::Archive(false) => Change::Restore,
                };
                ui::choice(
                    text(i18n.__(value.label())).size(13),
                    common == Some(value),
                    Some(apply(change)),
                )
            }));
            ui::options(items, 245.0)
        }
        Menu::Versions(field) => {
            let status = state.subtasks.release_status;
            let common = selected.first().map_or_else(Vec::new, |first| {
                first
                    .version_ids(field)
                    .iter()
                    .filter(|id| selected.iter().all(|task| task.version_ids(field).contains(id)))
                    .cloned()
                    .collect()
            });
            let releases = board
                .task_releases
                .iter()
                .filter(|release| release.status == status)
                .map(|release| &release.definition);
            let prompt = match field {
                TaskVersionField::Affected => "添加或移除影响版本…",
                TaskVersionField::Release => "添加或移除发布版本…",
            };
            column![
                search(i18n.__(prompt), input),
                desktop_task_board::board::release_tabs(i18n, field, status, |status| event(
                    Event::PickReleaseStatus(status)
                )),
                ui::options(
                    ui::label_choices(
                        i18n,
                        releases,
                        &common,
                        input,
                        None,
                        |release_id, selected| Some(apply(match field {
                            TaskVersionField::Affected =>
                                Change::AffectedVersion { release_id, selected },
                            TaskVersionField::Release => Change::Release { release_id, selected },
                        }))
                    ),
                    245.0
                ),
            ]
            .spacing(5)
            .into()
        }
        Menu::Labels | Menu::Modules => {
            let modules = menu == Menu::Modules;
            let (definitions, prompt) = if modules {
                (
                    board.task_modules.iter().map(|module| &module.definition).collect::<Vec<_>>(),
                    "添加或移除模块…",
                )
            } else {
                (board.task_labels.iter().collect(), "添加或移除标签…")
            };
            let ids = |task: &'a Task| if modules { &task.module_ids } else { &task.label_ids };
            let common = selected.first().map_or_else(Vec::new, |first| {
                ids(first)
                    .iter()
                    .filter(|id| selected.iter().all(|task| ids(task).contains(id)))
                    .cloned()
                    .collect()
            });
            column![
                search(i18n.__(prompt), input),
                ui::options(
                    ui::label_choices(i18n, definitions, &common, input, None, |id, selected| {
                        Some(apply(if modules {
                            Change::Module { module_id: id, selected }
                        } else {
                            Change::Label { label_id: id, selected }
                        }))
                    }),
                    245.0
                ),
            ]
            .spacing(5)
            .into()
        }
        Menu::DueDate => {
            let date = shared(selected, |task| task.due_date.as_deref())
                .flatten()
                .and_then(|value| value.parse().ok());
            ui::calendar_picker(
                i18n,
                state.calendar_month.or(date),
                date,
                i18n.__("清除日期"),
                Some(apply(Change::DueDate { date: None })),
                |step| event(Event::ShiftCalendar(step)),
                |date| apply(Change::DueDate { date: Some(date.to_string()) }),
            )
        }
        _ => more_choices(app, i18n, selected),
    }
}

fn more_choices<'a>(app: &'a App, i18n: I18n, selected: &[&'a Task]) -> Element<'a, Message> {
    let open = app.task_board.detail.subtasks.menu.as_ref();
    let start = matches!(open, Some(Menu::StartDate | Menu::StartCalendar)).then(|| {
        if open == Some(&Menu::StartCalendar) {
            ui::calendar_picker(
                i18n,
                app.task_board.detail.calendar_month,
                None,
                i18n.__("清除日期"),
                Some(apply(Change::StartDate { date: None })),
                |step| event(Event::ShiftCalendar(step)),
                |date| apply(Change::StartDate { date: Some(date.to_string()) }),
            )
        } else {
            ui::date_shortcut_options(i18n, true, Some(show(Menu::StartCalendar)), |date| {
                Some(apply(Change::StartDate { date: date.map(|date| date.to_string()) }))
            })
            .into()
        }
    });
    let parent = (open == Some(&Menu::Parent)).then(|| parent_options(app, i18n, selected));
    let properties = matches!(open, Some(Menu::Properties | Menu::Property(_)))
        .then(|| property_options(app, i18n, selected));

    column![
        side(
            ui::value(ui::mark(Icon::Calendar), i18n.__("开始日期"), false),
            Menu::StartDate,
            start,
            238.0
        ),
        side(
            ui::value(ui::mark(Icon::ArrowUp), i18n.__("设置父任务…"), false),
            Menu::Parent,
            parent,
            249.0
        ),
        ui::choice(
            ui::value(ui::mark(Icon::X), i18n.__("移除父任务"), false),
            false,
            Some(apply(Change::Parent { parent_task_id: None },))
        ),
        side(
            ui::value(ui::mark(Icon::Sliders), i18n.__("自定义属性"), false),
            Menu::Properties,
            properties,
            220.0
        ),
        settings_divider(),
        toolbar::command(
            Icon::Trash,
            &number_label(i18n, "删除 %s 个任务", selected.len()),
            Some(show(Menu::Delete)),
        ),
    ]
    .spacing(3)
    .into()
}

fn side<'a>(
    label: Element<'a, Message>,
    menu: Menu,
    body: Option<Element<'a, Message>>,
    width: f32,
) -> Element<'a, Message> {
    let trigger = ui::trigger(
        row![label, Space::new().width(Length::Fill), icon(Icon::ChevronRight)]
            .align_y(Alignment::Center),
        Some(show(menu)),
        body.is_some(),
    );
    match body {
        Some(body) => {
            SideOverlay::new(trigger, ui::picker_panel(body, width)).show(true).gap(4.0).into()
        }
        None => trigger,
    }
}

fn parent_options<'a>(app: &'a App, i18n: I18n, selected: &[&Task]) -> Element<'a, Message> {
    let detail = &app.task_board.detail;
    parent_picker(
        app,
        i18n,
        selected,
        &detail.input,
        Some(&detail.task_id),
        search(i18n.__("搜索任务…"), &detail.input),
        |id| apply(Change::Parent { parent_task_id: Some(id) }),
    )
}

pub(in crate::app::views::task_board) fn parent_picker<'a>(
    app: &App,
    i18n: I18n,
    selected: &[&Task],
    query: &str,
    current: Option<&str>,
    search: TextInput<'a, Message>,
    on_pick: impl Fn(String) -> Message,
) -> Element<'a, Message> {
    let query = query.trim().to_lowercase();
    let items =
        app.task_board
            .task_board_tasks
            .iter()
            .filter(|task| editable(task) && selected.iter().all(|selected| selected.id != task.id))
            .filter_map(|task| {
                let title = task_title(task);
                (title.to_lowercase().contains(&query) || task.id.to_lowercase().contains(&query))
                    .then(|| {
                        ui::choice(
                            row![
                                task_type::marker(i18n, task.task_type),
                                task_status_marker(task.status),
                                text(title).size(13).color_maybe(task_title_color(task)),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                            current == Some(task.id.as_str()),
                            Some(on_pick(task.id.clone())),
                        )
                    })
            });
    column![search, ui::options(column(items).spacing(2), 295.0)].spacing(6).into()
}

fn property_options<'a>(app: &'a App, i18n: I18n, selected: &[&'a Task]) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let Some(first) = selected.first().copied() else {
        return muted(i18n.__("无匹配选项")).into();
    };
    let mut properties =
        app.task_board.task_properties.iter().filter(|property| !property.archived).peekable();
    if properties.peek().is_none() {
        return container(muted(i18n.__("无匹配选项"))).padding([6, 9]).into();
    }
    let choices = properties.map(|property| {
        let active = Menu::Property(property.id.clone());
        let body = (state.subtasks.menu.as_ref() == Some(&active)).then(|| {
            let value = state.subtasks.property_draft.as_ref().map_or_else(
                || shared(selected, |task| task.properties.get(&property.id)).flatten(),
                Option::as_ref,
            );
            custom_properties::picker(app, first, i18n, property, value, true).map(property_message)
        });
        side(
            text(property.name.clone()).size(13).wrapping(text::Wrapping::WordOrGlyph).into(),
            active,
            body,
            274.0,
        )
    });
    column(choices).spacing(2).into()
}

fn property_message(message: Message) -> Message {
    match message {
        Message::TaskBoard(board_msg) => match *board_msg {
            TaskBoardMessage::Detail(action) => match action {
                DetailEvent::PickProperty { field_id, value } => {
                    apply(Change::Property { field_id, value })
                }
                DetailEvent::FieldInput(value) => event(Event::Input(value)),
                DetailEvent::ShiftCalendar(step) => event(Event::ShiftCalendar(step)),
                DetailEvent::SubmitPropertyInput(_) => event(Event::SubmitProperty),
                DetailEvent::EditPropertyText(action) => event(Event::EditText(action)),
                DetailEvent::AppendPropertyItem(item) => event(Event::AppendPropertyItem(item)),
                action => detail_event(action),
            },
            TaskBoardMessage::EditingTaskPropertyChanged { value, .. } => {
                event(Event::PropertyDraft(value))
            }
            other => Message::TaskBoard(Box::new(other)),
        },
        message => message,
    }
}

pub(super) fn delete_modal<'a>(
    app: &App,
    i18n: I18n,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let count = app.task_board.detail.subtasks.selected.len();
    batch_delete_modal(
        i18n,
        base,
        count,
        event(Event::Show(None)),
        (count > 0).then(|| apply(Change::Delete)),
    )
}

pub(in crate::app::views::task_board) fn batch_delete_modal<'a>(
    i18n: I18n,
    base: Element<'a, Message>,
    count: usize,
    close: Message,
    confirm: Option<Message>,
) -> Element<'a, Message> {
    let card = settings_modal_card(
        column![
            column![
                heading(number_label(i18n, "删除 %s 个任务？", count), 17),
                muted(i18n.__("删除后，所选任务和评论将从看板移除。恢复任务后可重新查看。"))
                    .size(14)
                    .line_height(1.45)
                    .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(8),
            settings_divider(),
            row![
                Space::new().width(Length::Fill),
                button(text(i18n.__("取消")).size(13))
                    .padding([7, 12])
                    .style(rounded_action_btn_style)
                    .on_press(close.clone()),
                button(text(i18n.__("删除")).size(13))
                    .padding([7, 12])
                    .style(danger_action_btn_style)
                    .on_press_maybe(confirm),
            ]
            .spacing(8),
        ]
        .spacing(14),
    );
    settings_modal_overlay_with_escape(base, close, card.width(Length::Fill).max_width(460))
}

fn number_label(i18n: I18n, label: &str, count: usize) -> String {
    i18n.format(label, &[count.to_string().into()]).expect("valid task count")
}
