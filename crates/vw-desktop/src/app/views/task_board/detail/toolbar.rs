use super::{discussion, event, icon, muted, property_rows as ui, quiet_action};
use crate::app::components::system_settings_common::settings_divider;
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::board::{task_status_marker, task_title, task_title_color};
use desktop_task_board::detail::{Event, Field, ToolbarPage};
use desktop_task_board::task_type;
use desktop_task_board::work_views::WorkPriorityLevel;
use desktop_task_model::{Task, TaskWorkflow};
use desktop_ui_controls::{overlays::SideOverlay, single_line_label::SingleLineLabel};
use iced::widget::{Container, button, column, container, mouse_area, row, text};
use iced::{Alignment, Element, Length};

pub(super) fn menu<'a>(
    app: &App,
    i18n: I18n,
    task: &Task,
    workflow: Option<&TaskWorkflow>,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let page = state.toolbar;
    let close = event(Event::ShowToolbar(None));
    let anchor = discussion::with_tooltip(
        button(icon(Icon::DotsThreeHorizontal))
            .padding(8)
            .style(move |theme, status| {
                let mut style = quiet_action(theme, status);
                if page.is_some() && status == button::Status::Active {
                    style.background = Some(theme.palette().text.scale_alpha(0.08).into());
                }
                style
            })
            .on_press_maybe((!state.write_pending()).then(|| {
                if page.is_some() { close.clone() } else { show(ToolbarPage::Actions) }
            })),
        i18n.__("更多操作"),
    );
    let Some(page) = page else { return anchor };
    let editable = !task.archived && !task.deleted && !state.write_pending();
    let detail = state.data.as_ref();
    let kind = detail.map_or(task.task_type, |detail| detail.task_type);
    let assignee = detail.and_then(|detail| detail.assignee.as_deref()).unwrap_or(&task.assignee);
    let priority = detail.and_then(|detail| detail.priority).unwrap_or(task.priority);
    let start = detail.and_then(|detail| detail.collaboration.start_date.as_deref());
    let due = detail.and_then(|detail| detail.collaboration.due_date.as_deref());
    let level = WorkPriorityLevel::for_priority(priority);
    let quick_actions = submenu(
        item(icon(Icon::Play), i18n.__("快捷操作"), None, true),
        ToolbarPage::QuickActions,
        (page == ToolbarPage::QuickActions).then_some(page),
        cfg!(not(target_arch = "wasm32")),
        || {
            #[cfg(not(target_arch = "wasm32"))]
            let entries = super::super::modals::quick_actions::toolbar_entries(app, &task.id);
            #[cfg(target_arch = "wasm32")]
            let entries = None;
            let entries = column(entries);
            ui::picker_panel(ui::options(entries, 360.0), 238.0)
        },
    );
    let mut actions = column![
        command(
            Icon::Pencil,
            i18n.__("重命名任务"),
            editable.then(|| event(Event::EditField(Some(Field::Title)))),
        ),
        command(Icon::Copy, i18n.__("复制任务"), editable.then(|| event(Event::CopyTask))),
        command(Icon::Plus, i18n.__("创建子任务"), editable.then(|| event(Event::CreateSubtask)),),
        quick_actions,
        settings_divider(),
    ]
    .spacing(3);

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
        let target = ToolbarPage::Property(field);
        actions = actions.push(submenu(
            item(marker, i18n.__(label), value, true),
            target,
            (page == target).then_some(page),
            editable && available,
            || {
                let (body, width) = match field {
                    Field::TaskType => {
                        (ui::task_type_picker(app, i18n, kind, editable), 230.0)
                    }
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
    ui::picker_popup(anchor, ui::options(actions, 460.0), 278.0, close, false)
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
