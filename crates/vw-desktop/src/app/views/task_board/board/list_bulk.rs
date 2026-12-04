use super::super::{
    LIST_BULK_INPUT_ID, color_menu,
    detail::{custom_properties, property_rows as ui},
    style::quiet_action,
    title_color,
};
use crate::app::components::system_settings_common::{
    SETTINGS_CONTROL_HEIGHT, icon_btn, primary_action_btn_style, settings_divider,
    settings_muted_text_style, settings_panel_style,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage as Board;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::bulk::{ListBulkAction as Action, ListBulkPicker as Picker};
use desktop_task_board::{detail::subtasks::shared, work_views::TaskFlag};
use desktop_task_model::Task;
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{button, column, container, row, text, tooltip};
use iced::{Alignment, Element, Font, Length};

mod catalog;
mod more;

pub(in crate::app::views::task_board) use more::with_list_bulk_modal;

pub(super) fn toolbar<'a>(app: &'a App, tasks: &[&'a Task]) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let pending = app.task_board.list_bulk_pending.is_some();
    let enabled = !tasks.is_empty() && !pending;
    let count = i18n.format("已选 %u 项", &[tasks.len().into()]).expect("valid selection count");
    let selection = row![
        text(count).size(13).font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }),
        icon_btn(
            Icon::X,
            i18n.__("取消选择"),
            enabled.then(|| Board::ClearListTaskSelection.into()),
        ),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    let controls = row![
        selection,
        picker(app, tasks, i18n, Picker::Status, "状态", enabled),
        picker(app, tasks, i18n, Picker::Priority, "优先级", enabled),
        picker(app, tasks, i18n, Picker::Assignee, "负责人", enabled),
        picker(app, tasks, i18n, Picker::Labels, "标签", enabled),
        picker(app, tasks, i18n, Picker::DueDate, "截止日期", enabled),
        title_color_picker(app, i18n, enabled),
        picker(app, tasks, i18n, Picker::More, "更多操作", enabled),
    ]
    .extend(
        pending
            .then(|| text(i18n.__("正在处理…")).size(12).style(settings_muted_text_style).into()),
    )
    .align_y(Alignment::Center)
    .spacing(6)
    .wrap()
    .vertical_spacing(6);
    container(container(controls).padding([5, 8]).style(settings_panel_style))
        .center_x(Length::Fill)
        .padding([0, 7])
        .into()
}

fn title_color_picker(app: &App, i18n: I18n, enabled: bool) -> Element<'_, Message> {
    let open = enabled && app.task_board.list_bulk_picker == Some(Picker::TitleColor);
    let trigger = color_menu::palette_button(
        i18n.__("标题颜色"),
        open,
        enabled.then(|| Board::ShowListBulkPicker((!open).then_some(Picker::TitleColor)).into()),
    );
    if !open {
        return trigger;
    }
    title_color::popover(
        i18n,
        trigger,
        &app.task_board.list_bulk_query,
        Board::ShowListBulkPicker(None).into(),
        |value| Board::SearchListBulkPicker(value).into(),
        |color| Board::ApplyListBulkAction(Action::SetTitleColor(color)).into(),
        false,
    )
}

fn picker<'a>(
    app: &'a App,
    tasks: &[&'a Task],
    i18n: I18n,
    picker: Picker,
    label: &'static str,
    enabled: bool,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let active = board.list_bulk_picker.as_ref();
    let open = enabled
        && (active == Some(&picker)
            || picker == Picker::More && active.is_some_and(more::contains));
    let trigger = action(
        i18n.__(label),
        open,
        enabled.then(|| Board::ShowListBulkPicker((!open).then(|| picker.clone())).into()),
    );
    if !open {
        return trigger;
    }

    let (body, width) = if picker == Picker::More {
        let Some(active) = active else { return trigger };
        more::view(app, tasks, i18n, active)
    } else {
        let Some(body) = picker_body(app, tasks, i18n, &picker, false, |action| {
            Board::ApplyListBulkAction(action).into()
        }) else {
            return trigger;
        };
        body
    };
    ui::picker_popup(trigger, body, width, Board::ShowListBulkPicker(None).into(), true)
}

pub(super) fn cell<'a>(
    app: &'a App,
    task: &'a Task,
    picker: Picker,
    value: Element<'a, Message>,
    width: Length,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let value = if width == Length::Fill
        && let Picker::Property(id) = &picker
        && let Some(stored) = task.properties.get(id)
        && let Some(field) = app.task_board.task_properties.iter().find(|field| &field.id == id)
    {
        custom_properties::summary(i18n, field, Some(stored))
    } else {
        value
    };
    let open = app
        .task_board
        .list_cell_picker
        .as_ref()
        .is_some_and(|(id, active)| id == &task.id && active == &picker);
    if !open && app.task_board.list_bulk_pending.is_some() {
        return value;
    }
    let close = Board::ShowListBulkPicker(None);
    let trigger: Element<'a, Message> = button(container(value).center_y(Length::Fill).clip(true))
        .width(width)
        .height(28)
        .padding([0, 5])
        .style(move |theme, status| {
            let mut style = quiet_action(theme, status);
            if open && status == button::Status::Active {
                style.background = Some(theme.palette().text.scale_alpha(0.08).into());
            }
            style
        })
        .on_press(if open {
            close.clone().into()
        } else {
            Board::ShowListCellPicker { task_id: task.id.clone(), picker: picker.clone() }.into()
        })
        .into();
    if !open {
        return if picker == Picker::Title {
            tooltip(trigger, text(i18n.__("重命名任务")).size(12), tooltip::Position::Top)
                .padding(6)
                .gap(4)
                .style(tooltip_dark_style)
                .into()
        } else {
            trigger
        };
    }
    let Some((body, width)) = picker_body(app, &[task], i18n, &picker, true, |action| {
        Board::ApplyListCellAction { task_id: task.id.clone(), action }.into()
    }) else {
        return trigger;
    };
    BelowOverlay::new(trigger, ui::picker_panel(body, width))
        .show(true)
        .within_window()
        .gap(4.0)
        .dismiss_on_escape()
        .on_close(close.into())
        .into()
}

fn picker_body<'a>(
    app: &'a App,
    tasks: &[&'a Task],
    i18n: I18n,
    picker: &Picker,
    inline: bool,
    apply: impl Fn(Action) -> Message,
) -> Option<(Element<'a, Message>, f32)> {
    let board = &app.task_board;
    let close = || Board::ShowListBulkPicker(None).into();
    let query = &board.list_bulk_query;
    let search = |value| Board::SearchListBulkPicker(value).into();
    Some(match picker {
        Picker::Title => {
            let title = query.trim();
            let save = (!title.is_empty()).then(|| apply(Action::Rename(title.to_owned())));
            (
                row![
                    ui::picker_search(i18n.__("任务标题"), query)
                        .id(LIST_BULK_INPUT_ID)
                        .on_input(search)
                        .on_submit_maybe(save.clone()),
                    button(text(i18n.__("保存")).size(13))
                        .padding([5, 10])
                        .style(|theme, status| {
                            let mut style = primary_action_btn_style(theme, status);
                            style.border.radius = 6.0.into();
                            style
                        })
                        .on_press_maybe(save),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
                320.0,
            )
        }
        Picker::TaskType => {
            let current = shared(tasks, |task| task.task_type);
            let options = ui::task_type_options(i18n, current, query, |kind| {
                Some(if current == Some(kind) { close() } else { apply(Action::SetTaskType(kind)) })
            });
            (
                column![
                    ui::picker_search(i18n.__("搜索任务类型"), query)
                        .id(LIST_BULK_INPUT_ID)
                        .on_input(search),
                    options,
                ]
                .spacing(6)
                .into(),
                230.0,
            )
        }
        Picker::Flag(flag) => {
            let current = shared(tasks, |task| flag.value(task));
            let choices = column(flag.options().iter().copied().map(|value| {
                let selected = current == Some(value);
                let message = if selected { close() } else { apply(Action::SetFlag(value)) };
                ui::choice(text(i18n.__(value.label())).size(13), selected, Some(message))
            }))
            .spacing(2);
            let width = if *flag == TaskFlag::Archive { 140.0 } else { 200.0 };
            (ui::options(choices, 292.0), width)
        }
        Picker::Status => {
            let workflow = board
                .task_board_settings
                .workflow()
                .unwrap_or_else(|| desktop_task_model::default_task_workflow().into());
            let current = shared(tasks, |task| task.status);
            let options =
                ui::bulk_status_options(i18n, current, Some(&workflow), query, |status| {
                    Some(if current == Some(status) {
                        close()
                    } else {
                        apply(Action::Move(status))
                    })
                });
            (
                column![
                    ui::picker_search(i18n.__("搜索状态"), query)
                        .id(LIST_BULK_INPUT_ID)
                        .on_input(search),
                    options
                ]
                .spacing(6)
                .into(),
                236.0,
            )
        }
        Picker::Priority => {
            let current = shared(tasks, |task| task.priority);
            let pick = |rank| {
                if current == Some(rank) { close() } else { apply(Action::SetPriority(rank)) }
            };
            let options =
                ui::priority_picker_options(i18n, current, inline, |rank| Some(pick(rank)));
            if inline {
                (options.into(), 176.0)
            } else {
                let input = ui::picker_search(i18n.__("输入数字"), query)
                    .id(LIST_BULK_INPUT_ID)
                    .on_input(search)
                    .on_submit_maybe(query.trim().parse().ok().map(pick));
                (options.push(settings_divider()).push(input).into(), 204.0)
            }
        }
        Picker::Assignee => {
            let current = shared(tasks, |task| task.assignee.as_str());
            let options = ui::assignee_options(
                app,
                &board.task_board_tasks,
                i18n,
                current,
                query,
                &board.recent_assignees,
                board.work_viewer_id.as_deref(),
                |id| {
                    Some(if current == Some(id.as_str()) {
                        close()
                    } else {
                        apply(Action::SetAssignee(id))
                    })
                },
            );
            (
                column![
                    ui::assignee_search(i18n, query).id(LIST_BULK_INPUT_ID).on_input(search),
                    settings_divider(),
                    options
                ]
                .spacing(5)
                .into(),
                270.0,
            )
        }
        Picker::Labels => (catalog::labels(app, tasks, i18n, apply), 260.0),
        Picker::StartCalendar => {
            (catalog::start_date(i18n, tasks, board.list_bulk_calendar_month, apply), 260.0)
        }
        Picker::DueDate => {
            (catalog::due_date(i18n, tasks, board.list_bulk_calendar_month, apply), 260.0)
        }
        Picker::Property(id) if inline => {
            let field =
                board.task_properties.iter().find(|field| field.id == *id && !field.archived)?;
            let task = *tasks.first()?;
            (
                more::property_editor(app, i18n, field, task, Some(task.properties.get(id)), true),
                274.0,
            )
        }
        _ => return None,
    })
}

fn action<'a>(label: &'a str, open: bool, on_press: Option<Message>) -> Element<'a, Message> {
    button(container(text(label).size(13)).center_y(Length::Fill))
        .padding([5, 9])
        .height(SETTINGS_CONTROL_HEIGHT)
        .style(move |theme, status| {
            let mut style = quiet_action(theme, status);
            if open && status == button::Status::Active {
                style.background = Some(theme.palette().text.scale_alpha(0.08).into());
            }
            style
        })
        .on_press_maybe(on_press)
        .into()
}
