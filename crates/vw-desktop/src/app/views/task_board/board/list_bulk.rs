use super::super::{LIST_BULK_INPUT_ID, detail::property_rows as ui, style::quiet_action};
use crate::app::components::system_settings_common::{
    SETTINGS_CONTROL_HEIGHT, icon_btn, settings_divider, settings_muted_text_style,
    settings_panel_style,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage as Board;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::bulk::{ListBulkAction as Action, ListBulkPicker as Picker};
use desktop_task_board::detail::subtasks::shared;
use desktop_task_model::Task;
use iced::widget::{button, column, container, row, text};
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
        super::super::color_menu::palette_button(
            i18n.__("标题颜色"),
            app.task_board.list_bulk_picker == Some(Picker::TitleColor),
            enabled.then(|| Board::ShowListBulkPicker(Some(Picker::TitleColor)).into()),
        ),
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
    let close = Board::ShowListBulkPicker(None);
    let trigger = action(
        i18n.__(label),
        open,
        enabled.then(|| Board::ShowListBulkPicker((!open).then(|| picker.clone())).into()),
    );
    if !open {
        return trigger;
    }

    let query = &board.list_bulk_query;
    let search = |value| Board::SearchListBulkPicker(value).into();
    let (body, width): (Element<'a, Message>, _) = match picker {
        Picker::Status => {
            let workflow = board
                .task_board_settings
                .workflow()
                .unwrap_or_else(|| desktop_task_model::default_task_workflow().into());
            let current = shared(tasks, |task| task.status);
            let options =
                ui::bulk_status_options(i18n, current, Some(&workflow), query, |status| {
                    Some(
                        if current == Some(status) {
                            close.clone()
                        } else {
                            Board::ApplyListBulkAction(Action::Move(status))
                        }
                        .into(),
                    )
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
                if current == Some(rank) {
                    close.clone()
                } else {
                    Board::ApplyListBulkAction(Action::SetPriority(rank))
                }
                .into()
            };
            let input = ui::picker_search(i18n.__("输入数字"), query)
                .id(LIST_BULK_INPUT_ID)
                .on_input(search)
                .on_submit_maybe(query.trim().parse().ok().map(pick));
            (
                ui::priority_options(i18n, current, |rank| Some(pick(rank)))
                    .push(settings_divider())
                    .push(input)
                    .into(),
                204.0,
            )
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
                    Some(
                        if current == Some(id.as_str()) {
                            close.clone()
                        } else {
                            Board::ApplyListBulkAction(Action::SetAssignee(id))
                        }
                        .into(),
                    )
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
        Picker::Labels => (catalog::labels(app, tasks, i18n), 260.0),
        Picker::DueDate => (catalog::due_date(i18n, tasks, board.list_bulk_calendar_month), 260.0),
        Picker::More => {
            let Some(active) = active else { return trigger };
            more::view(app, tasks, i18n, active)
        }
        _ => return trigger,
    };
    ui::picker_popup(trigger, body, width, close.into(), true)
}

fn action<'a>(label: &'a str, open: bool, on_press: Option<Message>) -> Element<'a, Message> {
    button(text(label).size(13))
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
