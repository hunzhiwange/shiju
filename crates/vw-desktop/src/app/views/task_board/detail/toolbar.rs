use super::{event, icon, muted, property_rows as ui, quiet_action, toolbar_icon_action};
use crate::app::components::system_settings_common::{rounded_action_btn_style, settings_divider};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::board::{task_status_marker, task_title, task_title_color};
use desktop_task_board::detail::{
    CommentTarget, Event, Field, ToolbarAnchor, ToolbarPage, time_tracking,
};
use desktop_task_board::task_type;
use desktop_task_board::work_views::{TaskFlag, TaskFlagValue, WorkPriorityLevel};
use desktop_task_model::{Task, TaskStatus, TaskWorkflow};
use desktop_ui_controls::overlays::{BelowOverlay, SideOverlay};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use iced::widget::{Container, Row, button, column, container, mouse_area, row, text};
use iced::{Alignment, Element, Length, border};

const SHORTCUT_BORDER_WIDTH: f32 = 1.0;

#[derive(Clone, Copy)]
enum Segment {
    Single,
    First,
    Middle,
    Last,
}

pub(super) fn view<'a>(
    app: &'a App,
    i18n: I18n,
    task: &Task,
    workflow: Option<&TaskWorkflow>,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let editable = !task.archived && !task.deleted && !state.write_pending();
    let assignee =
        state.data.as_ref().and_then(|detail| detail.assignee.as_deref()).unwrap_or(&task.assignee);
    let assign_open = state.toolbar_anchor == ToolbarAnchor::Assignee
        && state.toolbar == Some(ToolbarAnchor::Assignee.initial_page());
    let assign = dropdown_button(
        row![icon(Icon::Person), text(i18n.__("分配给")).size(13)],
        assign_open,
        toggle(ToolbarAnchor::Assignee, assign_open, editable),
        Segment::First,
    )
    .padding([5, 20]);
    let assign: Element<'_, Message> = if assign_open {
        dropdown(assign.into(), ui::assignee_picker(app, i18n, assignee, editable), 270.0, false)
    } else {
        assign.into()
    };
    row![
        shortcut(
            row![icon(Icon::Pencil), text(i18n.__("编辑")).size(13)],
            false,
            editable.then(|| event(Event::StartPromptEdit)),
            Segment::Single,
        ),
        shortcut(
            row![icon(Icon::ChatTextFill), text(i18n.__("备注")).size(13)],
            false,
            (editable && !state.load_failed && state.comment_target_exists(&CommentTarget::Task))
                .then(|| event(Event::ExpandComment(CommentTarget::Task))),
            Segment::Single,
        )
        .padding([5, 20]),
        row![assign, menu(app, i18n, task, workflow, ToolbarAnchor::More)]
            .spacing(-SHORTCUT_BORDER_WIDTH)
            .align_y(Alignment::Center),
        workflow_group(app, i18n, task, workflow, editable),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .wrap()
    .into()
}

fn workflow_group<'a>(
    app: &App,
    i18n: I18n,
    task: &Task,
    workflow: Option<&TaskWorkflow>,
    editable: bool,
) -> Element<'a, Message> {
    let statuses: Vec<_> = workflow
        .filter(|_| !task.archived && !task.deleted)
        .into_iter()
        .flat_map(|workflow| workflow.selectable_statuses_after(task.status).rev())
        .map(|definition| definition.status)
        .collect();
    let (quick, remaining) = statuses.split_at(statuses.len().min(2));
    let mut group = row![].spacing(-SHORTCUT_BORDER_WIDTH).align_y(Alignment::Center);
    for (index, &status) in quick.iter().enumerate() {
        let label = ui::workflow_status_label(i18n, status, workflow);
        group = group.push(shortcut(
            row![
                task_status_marker(status),
                container(SingleLineLabel::new(label, 13.0).shrink()).max_width(112),
            ],
            false,
            editable.then(|| event(Event::PickStatus(status))),
            if index == 0 { Segment::First } else { Segment::Middle },
        ));
    }

    let state = &app.task_board.detail;
    let source = ToolbarAnchor::Workflow;
    let page = state.toolbar.filter(|_| state.toolbar_anchor == source);
    let open = page.is_some();
    let can_set_flags = !task.deleted && !state.write_pending();
    let segment = if quick.is_empty() { Segment::Single } else { Segment::Last };
    let anchor = dropdown_button(
        row![text(i18n.__("更多工作流动作")).size(13)],
        open,
        toggle(source, open, can_set_flags),
        segment,
    );
    let more = if let Some(page) = page {
        let actions =
            workflow_actions(i18n, task, workflow, remaining, page, editable, can_set_flags);
        dropdown(anchor.into(), actions, 254.0, false)
    } else {
        anchor.into()
    };
    group.push(more).wrap().vertical_spacing(3).into()
}

fn workflow_actions(
    i18n: I18n,
    task: &Task,
    workflow: Option<&TaskWorkflow>,
    statuses: &[TaskStatus],
    page: ToolbarPage,
    editable: bool,
    can_set_flags: bool,
) -> Element<'static, Message> {
    let mut actions = column![].spacing(3);
    if !statuses.is_empty() {
        let choices = column(statuses.iter().copied().map(|status| {
            ui::choice(
                ui::status_value(i18n, status, workflow),
                false,
                editable.then(|| event(Event::PickStatus(status))),
            )
        }))
        .spacing(2);
        actions = actions.push(ui::options(choices, 224.0)).push(settings_divider());
    }
    let archive_label = if task.archived { "撤掉归档" } else { "归档" };
    let archive = command(
        Icon::Archive,
        i18n.__(archive_label),
        can_set_flags.then(|| event(Event::SetTaskFlag(TaskFlagValue::Archive(!task.archived)))),
    );
    let resolution = ToolbarPage::WorkflowResolution;
    let resolution_menu = submenu(
        item(icon(Icon::CheckCircle), i18n.__("解决结果"), None, true),
        resolution,
        (page == resolution).then_some(page),
        can_set_flags,
        || {
            let choices =
                column(ui::task_flag_choices(i18n, task, TaskFlag::Resolution, can_set_flags))
                    .spacing(2);
            ui::picker_panel(ui::options(choices, 292.0), 238.0)
        },
    );
    actions
        .push(container(column![archive, settings_divider(), resolution_menu].spacing(3)).padding([0, 7]))
        .into()
}

pub(super) fn header_menu<'a>(
    app: &App,
    i18n: I18n,
    task: &Task,
    workflow: Option<&TaskWorkflow>,
) -> Element<'a, Message> {
    menu(app, i18n, task, workflow, ToolbarAnchor::Header)
}

fn menu<'a>(
    app: &App,
    i18n: I18n,
    task: &Task,
    workflow: Option<&TaskWorkflow>,
    source: ToolbarAnchor,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let page = state.toolbar.filter(|_| state.toolbar_anchor == source);
    let open = page.is_some();
    let in_header = source == ToolbarAnchor::Header;
    let message = toggle(source, open, !state.write_pending());
    let anchor = if in_header {
        toolbar_icon_action(Icon::DotsThreeHorizontal, i18n.__("更多操作"), open, message)
    } else {
        dropdown_button(row![text(i18n.__("更多")).size(13)], open, message, Segment::Last).into()
    };
    let Some(page) = page else { return anchor };
    let editable = !task.archived && !task.deleted && !state.write_pending();
    let detail = state.data.as_ref();
    let kind = detail.map_or(task.task_type, |detail| detail.task_type);
    let assignee = detail.and_then(|detail| detail.assignee.as_deref()).unwrap_or(&task.assignee);
    let priority = detail.and_then(|detail| detail.priority).unwrap_or(task.priority);
    let start = detail.and_then(|detail| detail.collaboration.start_date.as_deref());
    let due = detail.and_then(|detail| detail.collaboration.due_date.as_deref());
    let level = WorkPriorityLevel::for_priority(priority);
    let collaboration = editable && detail.is_some();
    let mut actions = column![].spacing(3);
    if in_header {
        actions = actions.push(command(
            Icon::Pencil,
            i18n.__("重命名任务"),
            editable.then(|| event(Event::EditField(Some(Field::Title)))),
        ));
    }
    actions = actions.extend([
        command(Icon::Copy, i18n.__("复制任务"), editable.then(|| event(Event::CopyTask))),
        command(Icon::Plus, i18n.__("创建子任务"), editable.then(|| event(Event::CreateSubtask))),
        command(
            Icon::Clock,
            i18n.__("记录工时"),
            collaboration.then(|| event(Event::TimeTracking(time_tracking::Event::AddLog))),
        ),
    ]);
    #[cfg(not(target_arch = "wasm32"))]
    {
        actions = actions
            .push(command(
                Icon::Paperclip,
                i18n.__("添加附件"),
                collaboration.then(|| event(Event::PickAttachment(None))),
            ))
            .push(submenu(
                item(icon(Icon::Play), i18n.__("快捷操作"), None, true),
                ToolbarPage::QuickActions,
                (page == ToolbarPage::QuickActions).then_some(page),
                true,
                || {
                    let entries =
                        super::super::modals::quick_actions::toolbar_entries(app, &task.id);
                    ui::picker_panel(ui::options(column(entries), 360.0), 238.0)
                },
            ));
    }
    actions = actions.push(settings_divider());

    let properties = [
        (
            Field::TaskType,
            task_type::icon(kind),
            "任务类型",
            Some(task_type::label(i18n, kind).to_owned()),
            true,
        ),
        (
            Field::Status,
            task_status_marker(task.status),
            "状态",
            Some(ui::workflow_status_label(i18n, task.status, workflow)),
            workflow.is_some(),
        ),
        (
            Field::Priority,
            super::super::work_filter_picker::priority_marker(level),
            "优先级",
            Some(i18n.__(level.label()).to_owned()),
            true,
        ),
        (
            Field::Assignee,
            icon(Icon::Person).into(),
            "负责人",
            (!assignee.is_empty()).then(|| super::display_author(i18n, assignee).to_owned()),
            true,
        ),
        (
            Field::StartDate,
            icon(Icon::Calendar).into(),
            "开始日期",
            start.map(|raw| ui::date_label(i18n, raw)),
            detail.is_some(),
        ),
        (
            Field::DueDate,
            icon(Icon::Calendar).into(),
            "截止日期",
            due.map(|raw| ui::date_label(i18n, raw)),
            detail.is_some(),
        ),
    ];
    for (field, marker, label, value, available) in properties {
        if !in_header && matches!(field, Field::Assignee | Field::Status) {
            continue;
        }
        let target = ToolbarPage::Property(field);
        actions = actions.push(submenu(
            item(marker, i18n.__(label), value, true),
            target,
            (page == target).then_some(page),
            editable && available,
            || {
                let (body, width) = match field {
                    Field::TaskType => (ui::task_type_picker(app, i18n, kind, editable), 230.0),
                    Field::Status => {
                        (ui::status_picker(app, i18n, task.status, workflow, editable), 236.0)
                    }
                    Field::Priority => (ui::priority_picker(app, i18n, priority, editable), 204.0),
                    Field::Assignee => (ui::assignee_picker(app, i18n, assignee, editable), 270.0),
                    Field::StartDate => (ui::date_shortcuts(i18n, start, field, editable), 140.0),
                    Field::DueDate => (ui::date_shortcuts(i18n, due, field, editable), 140.0),
                    _ => unreachable!("task toolbar property"),
                };
                ui::picker_panel(body, width)
            },
        ));
    }

    let pinned = app.task_board.pinned_tasks.contains(&task.id);
    let relation_panel = submenu(
        item(icon(Icon::GitBranch), i18n.__("关系"), None, true),
        ToolbarPage::Relations,
        matches!(
            page,
            ToolbarPage::Relations
                | ToolbarPage::Parent
                | ToolbarPage::Child
                | ToolbarPage::Duplicate
        )
        .then_some(page),
        editable && detail.is_some(),
        || ui::picker_panel(relation_menu(app, i18n, task, page, editable), 252.0),
    );
    let actions = actions
        .push(settings_divider())
        .push(command(
            if pinned { Icon::StarFill } else { Icon::Star },
            i18n.__(if pinned { "从侧边栏取消固定" } else { "固定到侧边栏" }),
            (!task.deleted).then(|| TaskBoardMessage::TogglePinnedTask(task.id.clone()).into()),
        ))
        .push(command(Icon::Search, i18n.__("在侧边栏中定位"), Some(event(Event::LocateInSidebar))))
        .push(command(
            Icon::FolderOpen,
            i18n.__("复制本地工作目录路径"),
            Some(event(Event::CopyWorkDirectory)),
        ))
        .push(settings_divider())
        .push(relation_panel)
        .push(settings_divider())
        .push(command(
            Icon::Trash,
            i18n.__("删除任务"),
            (!task.deleted && !state.write_pending())
                .then(|| event(Event::EditField(Some(Field::Delete)))),
        ));
    dropdown(anchor, ui::options(actions, 460.0), 278.0, in_header)
}

fn dropdown_button<'a>(
    label: Row<'a, Message>,
    open: bool,
    message: Option<Message>,
    segment: Segment,
) -> button::Button<'a, Message> {
    shortcut(label.push(icon(Icon::ChevronDown)), open, message, segment)
}

fn toggle(source: ToolbarAnchor, open: bool, enabled: bool) -> Option<Message> {
    if open {
        Some(event(Event::ShowToolbar(None)))
    } else {
        enabled.then(|| event(Event::OpenToolbar(source)))
    }
}

fn shortcut<'a>(
    label: Row<'a, Message>,
    highlighted: bool,
    message: Option<Message>,
    segment: Segment,
) -> button::Button<'a, Message> {
    button(label.spacing(6).align_y(Alignment::Center))
        .padding([5, 9])
        .style(move |theme, status| {
            let status = if highlighted
                && matches!(status, button::Status::Active | button::Status::Disabled)
            {
                button::Status::Pressed
            } else {
                status
            };
            let mut style = rounded_action_btn_style(theme, status);
            // Adjacent segments overlap by this width to form a single divider.
            style.border.width = SHORTCUT_BORDER_WIDTH;
            style.border.radius = match segment {
                Segment::Single => border::radius(6),
                Segment::First => border::top_left(6).bottom_left(6),
                Segment::Middle => border::radius(0),
                Segment::Last => border::top_right(6).bottom_right(6),
            };
            style
        })
        .on_press_maybe(message)
}

fn dropdown<'a>(
    anchor: Element<'a, Message>,
    body: Element<'a, Message>,
    width: f32,
    align_right: bool,
) -> Element<'a, Message> {
    BelowOverlay::new(anchor, ui::picker_panel(body, width))
        .show(true)
        .within_window()
        .align_right(align_right)
        .gap(4.0)
        .dismiss_on_escape()
        .capture_keyboard()
        .on_close(event(Event::ShowToolbar(None)))
        .into()
}

fn show(page: ToolbarPage) -> Message {
    event(Event::ShowToolbar(Some(page)))
}

fn submenu<'a>(
    trigger: button::Button<'a, Message>,
    target: ToolbarPage,
    active: Option<ToolbarPage>,
    enabled: bool,
    panel: impl FnOnce() -> Container<'a, Message>,
) -> Element<'a, Message> {
    let trigger = trigger
        .style(move |theme, status| {
            let mut style = quiet_action(theme, status);
            if active.is_some() && status == button::Status::Active {
                style.background = Some(theme.palette().text.scale_alpha(0.07).into());
            }
            style
        })
        .on_press_maybe(enabled.then(|| show(target)));
    if let Some(page) = active {
        SideOverlay::new(trigger, panel())
            .show(true)
            .gap(4.0)
            .on_mouse_exit(event(Event::DismissToolbarSubmenu(page)))
            .into()
    } else if enabled {
        mouse_area(trigger).on_enter(show(target)).into()
    } else {
        trigger.into()
    }
}

fn item(
    marker: impl Into<Element<'static, Message>>,
    label: &str,
    value: Option<String>,
    submenu: bool,
) -> button::Button<'static, Message> {
    let mut body = row![
        container(marker).width(16).align_x(Alignment::Center),
        text(label.to_owned()).size(13).width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some(value) = value {
        body =
            body.push(container(SingleLineLabel::new(value, 12.0)).max_width(90).style(|theme| {
                container::Style {
                    text_color: super::settings_muted_text_style(theme).color,
                    ..Default::default()
                }
            }));
    }
    if submenu {
        body = body.push(icon(Icon::ChevronRight));
    }
    button(body).padding([6, 9]).width(Length::Fill)
}

pub(in crate::app::views::task_board) fn command(glyph: Icon, label: &str, message: Option<Message>) -> Element<'static, Message> {
    let mut marker = icon(glyph);
    let destructive = glyph == Icon::Trash;
    if destructive && message.is_some() {
        marker = marker.style(|theme, _| iced::widget::svg::Style {
            color: Some(theme.extended_palette().danger.base.color),
        });
    }
    item(marker, label, None, false)
        .style(move |theme, status| {
            let mut style = quiet_action(theme, status);
            if destructive && status != button::Status::Disabled {
                style.text_color = theme.extended_palette().danger.base.color;
            }
            style
        })
        .on_press_maybe(message)
        .into()
}

fn relation_menu<'a>(
    app: &App,
    i18n: I18n,
    task: &Task,
    page: ToolbarPage,
    editable: bool,
) -> Element<'a, Message> {
    let heading = match page {
        ToolbarPage::Parent => Some("设置父任务"),
        ToolbarPage::Child => Some("添加子任务"),
        ToolbarPage::Duplicate => Some("选择原任务"),
        _ => None,
    };
    if let Some(heading) = heading {
        let back = command(Icon::ChevronLeft, i18n.__(heading), Some(show(ToolbarPage::Relations)));
        return column![back, settings_divider(), relations(app, i18n, task, page, editable)]
            .spacing(5)
            .into();
    }
    let mut choices = column![command(
        Icon::ArrowUp,
        i18n.__("设置父任务…"),
        editable.then(|| show(ToolbarPage::Parent)),
    )]
    .spacing(3);
    if app.task_board.detail.data.as_ref().is_some_and(|detail| detail.parent_task_id.is_some()) {
        choices = choices.push(command(
            Icon::X,
            i18n.__("移除父任务"),
            editable.then(|| event(Event::SetParent(None))),
        ));
    }
    choices = choices
        .push(command(
            Icon::ArrowDown,
            i18n.__("添加子任务…"),
            editable.then(|| show(ToolbarPage::Child)),
        ))
        .push(command(
            Icon::Link45Deg,
            i18n.__("标记为重复…"),
            editable.then(|| show(ToolbarPage::Duplicate)),
        ));
    if app
        .task_board
        .detail
        .data
        .as_ref()
        .is_some_and(|detail| detail.duplicate_of_task_id.is_some())
    {
        choices = choices.push(command(
            Icon::X,
            i18n.__("清除重复标记"),
            editable.then(|| event(Event::SetDuplicateOf(None))),
        ));
    }
    choices.into()
}

fn relations<'a>(
    app: &App,
    i18n: I18n,
    task: &Task,
    page: ToolbarPage,
    editable: bool,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let Some(detail) = &state.data else { return muted(i18n.__("加载中")).into() };
    let query = state.input.trim().to_lowercase();
    let current_parent = detail.parent_task_id.as_deref();
    let original = detail.duplicate_of_task_id.as_deref();
    let choices = app
        .task_board
        .task_board_tasks
        .iter()
        .filter(|candidate| {
            candidate.id != task.id
                && !candidate.deleted
                && !candidate.archived
                && (page == ToolbarPage::Duplicate
                    || !detail.child_task_ids.contains(&candidate.id)
                        && (page != ToolbarPage::Child
                            || current_parent != Some(candidate.id.as_str())))
        })
        .filter_map(|candidate| {
            let title = task_title(candidate);
            if !title.to_lowercase().contains(&query)
                && !candidate.id.to_lowercase().contains(&query)
            {
                return None;
            }
            let id = Some(candidate.id.as_str());
            let selected = match page {
                ToolbarPage::Parent => current_parent == id,
                ToolbarPage::Duplicate => original == id,
                _ => false,
            };
            let pick = (editable && !selected).then(|| {
                event(match page {
                    ToolbarPage::Parent => Event::SetParent(Some(candidate.id.clone())),
                    ToolbarPage::Duplicate => Event::SetDuplicateOf(Some(candidate.id.clone())),
                    _ => Event::AddChild(candidate.id.clone()),
                })
            });
            Some(ui::choice(
                row![
                    task_type::marker(i18n, candidate.task_type),
                    task_status_marker(candidate.status),
                    SingleLineLabel::new(title, 13.0).color_maybe(task_title_color(candidate)),
                ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                selected,
                pick,
            ))
        })
        .collect::<Vec<_>>();
    let list = if choices.is_empty() {
        column![container(muted(i18n.__("无匹配选项"))).padding([6, 9])]
    } else {
        column(choices).spacing(2)
    };
    column![ui::search(i18n.__("请输入查找关键字"), &state.input), ui::options(list, 260.0)]
        .spacing(5)
        .into()
}
