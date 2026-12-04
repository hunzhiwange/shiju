use super::{LIST_BULK_INPUT_ID, ui};
use crate::app::components::system_settings_common::{
    icon_btn, settings_divider, settings_muted_text_style,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage as Board;
use crate::app::{App, Message};
use chrono::{Datelike, Local, Months, NaiveDate};
use desktop_assets::assets::Icon;
use desktop_task_board::bulk::ListBulkAction as Action;
use desktop_task_board::detail::subtasks::shared;
use desktop_task_model::Task;
use iced::widget::{column, container, row, text};
use iced::{Alignment, Element, Length};

pub(super) fn labels<'a>(
    app: &App,
    tasks: &[&Task],
    i18n: I18n,
    apply: impl Fn(Action) -> Message,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let query = &board.list_bulk_query;
    let normalized = query.trim().to_lowercase();
    let catalog =
        board.task_labels.iter().filter(|label| label.name.to_lowercase().contains(&normalized));
    let mut choices = catalog
        .filter_map(|label| {
            let count = tasks.iter().filter(|task| task.label_ids.contains(&label.id)).count();
            if label.archived && count == 0 {
                return None;
            }

            let all = count == tasks.len();
            let mixed = count > 0 && !all;
            let set_label = |selected| apply(Action::SetLabel { id: label.id.clone(), selected });
            let count = mixed.then(|| {
                let caption = i18n
                    .format("%u/%u 项", &[count.into(), tasks.len().into()])
                    .expect("valid label count");
                text(caption).size(11).style(settings_muted_text_style).into()
            });
            let label_row = row![container(ui::label_value(label)).width(Length::Fill)]
                .extend(count)
                .spacing(6)
                .align_y(Alignment::Center);
            let choice = ui::choice(label_row, all, Some(set_label(!all && !label.archived)));
            let remove = (mixed && !label.archived)
                .then(|| icon_btn(Icon::X, i18n.__("移除标签"), Some(set_label(false))));
            Some(row![choice].extend(remove).align_y(Alignment::Center).into())
        })
        .peekable();
    let items = if choices.peek().is_some() {
        column(choices).spacing(2)
    } else {
        column![
            container(text(i18n.__("无匹配选项")).size(13).style(settings_muted_text_style))
                .padding([6, 9])
        ]
    };
    let clear = tasks.iter().any(|task| !task.label_ids.is_empty());
    column![
        ui::picker_search(i18n.__("添加或移除标签…"), query)
            .id(LIST_BULK_INPUT_ID)
            .on_input(|query| Board::SearchListBulkPicker(query).into()),
        ui::options(items, 245.0),
        settings_divider(),
        ui::choice(
            ui::value(ui::mark(Icon::X), i18n.__("清除所有标签"), false),
            false,
            clear.then(|| apply(Action::ClearLabels)),
        ),
    ]
    .spacing(5)
    .into()
}

pub(super) fn start_date<'a>(
    i18n: I18n,
    tasks: &[&Task],
    month: Option<NaiveDate>,
    apply: impl Fn(Action) -> Message,
) -> Element<'a, Message> {
    date(
        i18n,
        tasks,
        month,
        "无开始日期",
        |task| task.start_date.as_deref(),
        |date| apply(Action::SetStartDate(date)),
    )
}

pub(super) fn due_date<'a>(
    i18n: I18n,
    tasks: &[&Task],
    month: Option<NaiveDate>,
    apply: impl Fn(Action) -> Message,
) -> Element<'a, Message> {
    date(
        i18n,
        tasks,
        month,
        "无截止日期",
        |task| task.due_date.as_deref(),
        |date| apply(Action::SetDueDate(date)),
    )
}

fn date<'a>(
    i18n: I18n,
    tasks: &[&Task],
    month: Option<NaiveDate>,
    empty: &str,
    value: impl Fn(&Task) -> Option<&str>,
    apply: impl Fn(Option<String>) -> Message,
) -> Element<'a, Message> {
    let current = shared(tasks, &value).and_then(|raw| match raw {
        Some(raw) => raw.parse::<NaiveDate>().ok().map(Some),
        None => Some(None),
    });
    let month = month.or(current.flatten()).unwrap_or_else(|| Local::now().date_naive());
    let base = month.with_day(1).unwrap_or(month);
    let clear = tasks.iter().any(|task| value(task).is_some()).then(|| apply(None));
    ui::calendar_picker_for_selection(
        i18n,
        Some(base),
        current,
        i18n.__(empty),
        clear,
        move |offset| Board::SetListBulkCalendarMonth(shift_month(base, offset)).into(),
        |date| {
            if current == Some(Some(date)) {
                Board::ShowListBulkPicker(None).into()
            } else {
                apply(Some(date.to_string()))
            }
        },
    )
}

pub(super) fn shift_month(month: NaiveDate, offset: i32) -> NaiveDate {
    let base = month.with_day(1).unwrap_or(month);
    let step = Months::new(offset.unsigned_abs());
    let next =
        if offset < 0 { base.checked_sub_months(step) } else { base.checked_add_months(step) };
    next.unwrap_or(base)
}
