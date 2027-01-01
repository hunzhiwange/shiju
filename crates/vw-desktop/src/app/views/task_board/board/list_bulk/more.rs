use super::super::super::{
    detail::{custom_properties, subtasks, toolbar},
    search,
};
use super::{LIST_BULK_INPUT_ID, catalog, ui};
use crate::app::components::system_settings::task_settings::properties::property_icon;
use crate::app::components::system_settings_common::{
    primary_action_btn_style, settings_divider, settings_muted_text_style,
};
use crate::app::i18n::I18n;
use crate::app::message::{TaskBoardMessage as Board, task_board};
use crate::app::{App, Message};
use chrono::{Local, NaiveDate};
use desktop_assets::assets::Icon;
use desktop_task_board::bulk::{ListBulkAction as Action, ListBulkPicker as Picker};
use desktop_task_board::detail::{Event as DetailEvent, subtasks::shared};
use desktop_task_model::Task;
use desktop_ui_controls::overlays::SideOverlay;
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskPropertyDto as Property, AgentSchedulerTaskPropertyKind as Kind,
    AgentSchedulerTaskPropertyValue as Value,
};

pub(super) fn contains(picker: &Picker) -> bool {
    matches!(
        picker,
        Picker::StartDate | Picker::StartCalendar | Picker::Properties | Picker::Property(_)
    )
}

pub(super) fn view<'a>(
    app: &'a App,
    tasks: &[&'a Task],
    i18n: I18n,
    picker: &Picker,
) -> (Element<'a, Message>, f32) {
    let board = &app.task_board;
    match picker {
        Picker::StartCalendar => (
            catalog::start_date(i18n, tasks, board.list_bulk_calendar_month, |action| {
                Board::ApplyListBulkAction(action).into()
            }),
            260.0,
        ),
        Picker::Properties => {
            let mut fields =
                board.task_properties.iter().filter(|field| !field.archived).peekable();
            let content = if fields.peek().is_some() {
                ui::options(
                    column(fields.map(|field| {
                        submenu(
                            property_icon(field.icon),
                            &field.name,
                            Picker::Property(field.id.clone()),
                            false,
                        )
                    }))
                    .spacing(2),
                    276.0,
                )
            } else {
                container(text(i18n.__("无匹配选项")).size(13).style(settings_muted_text_style))
                    .padding([6, 9])
                    .into()
            };
            (page(i18n.__("自定义属性"), Picker::More, content), 250.0)
        }
        Picker::Property(id) => {
            let field =
                board.task_properties.iter().find(|field| !field.archived && field.id == *id);
            let (Some(field), Some(&task)) = (field, tasks.first()) else {
                return (Space::new().into(), 274.0);
            };
            let stored = shared(tasks, |task| task.properties.get(id));
            let editor = property_editor(app, i18n, field, task, stored, false);
            (page(&field.name, Picker::Properties, editor), 274.0)
        }
        _ => (commands(app, tasks, i18n, picker == &Picker::StartDate), 248.0),
    }
}

pub(super) fn property_editor<'a>(
    app: &'a App,
    i18n: I18n,
    field: &'a Property,
    task: &'a Task,
    stored: Option<Option<&'a Value>>,
    inline: bool,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let enabled = board.list_bulk_pending.is_none();
    let draft = board.list_bulk_property_draft.as_ref().map(Option::as_ref);
    let current = draft.or(stored);
    let input = custom_properties::PickerInput {
        query: &board.list_bulk_query,
        text: &board.list_bulk_property_text,
        month: board.list_bulk_calendar_month,
        input_id: LIST_BULK_INPUT_ID,
        creator: task.created_by.as_deref(),
        mixed: current.is_none(),
    };
    let month = input.month.unwrap_or_else(|| Local::now().date_naive());
    let task_id = inline.then_some(task.id.as_str());
    let editor = custom_properties::picker_with_input(
        app,
        task,
        i18n,
        field,
        current.flatten(),
        enabled,
        input,
    )
    .map(move |message| property_message(month, task_id, message));
    if inline && matches!(field.kind, Kind::Text | Kind::Number | Kind::Link) {
        let save = (enabled && draft.is_some_and(custom_properties::valid_property_input))
            .then(|| Board::SubmitListBulkProperty.into());
        column![
            editor,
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
        .into()
    } else {
        editor
    }
}

fn commands<'a>(app: &App, tasks: &[&Task], i18n: I18n, start_open: bool) -> Element<'a, Message> {
    let has_parent = tasks.iter().any(|task| app.task_board.task_parent_ids.contains_key(&task.id));
    let delete =
        i18n.format("删除 %s 个任务", &[tasks.len().to_string().into()]).expect("valid task count");
    column![
        start_date_shortcuts(tasks, i18n, start_open),
        toolbar::command(Icon::ArrowUp, i18n.__("设置父任务…"), Some(show(Picker::Parent))),
        toolbar::command(
            Icon::X,
            i18n.__("移除父任务"),
            has_parent.then(|| apply(Action::SetParent(None)))
        ),
        submenu(Icon::Sliders, i18n.__("自定义属性"), Picker::Properties, false),
        toolbar::command(Icon::Archive, i18n.__("归档"), Some(apply(Action::Archive))),
        settings_divider(),
        toolbar::command(Icon::Trash, &delete, Some(show(Picker::Delete))),
    ]
    .spacing(3)
    .into()
}

fn start_date_shortcuts<'a>(tasks: &[&Task], i18n: I18n, open: bool) -> Element<'a, Message> {
    let picker = if open { Picker::More } else { Picker::StartDate };
    let trigger = submenu(Icon::Calendar, i18n.__("开始日期"), picker, open);
    if !open {
        return trigger;
    }

    let allow_clear = tasks.iter().any(|task| task.start_date.is_some());
    let shortcuts =
        ui::date_shortcut_options(i18n, allow_clear, Some(show(Picker::StartCalendar)), |date| {
            Some(apply(Action::SetStartDate(date.map(|date| date.to_string()))))
        });
    SideOverlay::new(trigger, ui::picker_panel(shortcuts, 154.0)).gap(4.0).show(true).into()
}

fn submenu<'a>(icon: Icon, label: &str, picker: Picker, open: bool) -> Element<'a, Message> {
    ui::trigger(
        row![
            ui::value(ui::mark(icon), label.to_owned(), false),
            Space::new().width(Length::Fill),
            ui::mark(Icon::ChevronRight)
        ]
        .align_y(Alignment::Center),
        Some(show(picker)),
        open,
    )
}

fn page<'a>(name: &str, previous: Picker, content: Element<'a, Message>) -> Element<'a, Message> {
    column![
        toolbar::command(Icon::ChevronLeft, name, Some(show(previous))),
        settings_divider(),
        content
    ]
    .spacing(5)
    .into()
}

fn show(picker: Picker) -> Message {
    Board::ShowListBulkPicker(Some(picker)).into()
}

fn apply(action: Action) -> Message {
    Board::ApplyListBulkAction(action).into()
}

fn property_message(month: NaiveDate, task_id: Option<&str>, message: Message) -> Message {
    match message {
        Message::TaskBoard(board_msg) => match *board_msg {
            Board::Detail(action) => match action {
                DetailEvent::PickProperty { field_id, value } => {
                    let action = Action::SetProperty { field_id, value };
                    match task_id {
                        Some(task_id) => {
                            Board::ApplyListCellAction { task_id: task_id.to_owned(), action }
                                .into()
                        }
                        None => apply(action),
                    }
                }
                DetailEvent::FieldInput(input) => Board::SearchListBulkPicker(input).into(),
                DetailEvent::ShiftCalendar(step) => {
                    Board::SetListBulkCalendarMonth(catalog::shift_month(month, step)).into()
                }
                DetailEvent::SubmitPropertyInput(_) => Board::SubmitListBulkProperty.into(),
                DetailEvent::EditPropertyText(action) => {
                    Board::EditListBulkPropertyText(action).into()
                }
                DetailEvent::AppendPropertyItem(item) => {
                    Board::AppendListBulkPropertyItem(item).into()
                }
                _ => Message::None,
            },
            Board::EditingTaskPropertyChanged { value, .. } => {
                Board::DraftListBulkProperty(value).into()
            }
            other => Message::TaskBoard(Box::new(other)),
        },
        message => message,
    }
}

pub(in crate::app::views::task_board) fn with_list_bulk_modal<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    if app.navigation_panels.show_system_settings
        || app.task_board.task_board_create_modal_open
        || app.task_board.task_board_viewing_logs.is_some()
        || app.task_board.task_board_settings_modal_open
        || app.task_board.work_search.is_some()
    {
        return base;
    }
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let close = Board::ShowListBulkPicker(None).into();
    if task_board::list_bulk_parent_open(app) {
        let query = &app.task_board.list_bulk_query;
        return search::task_picker_modal(
            i18n,
            base,
            query,
            task_board::list_bulk_parent_candidates(app, query),
            close,
            |input| Board::SearchListBulkPicker(input).into(),
            |task| apply(Action::SetParent(Some(task.id.clone()))),
            LIST_BULK_INPUT_ID,
        );
    }
    let count = task_board::list_bulk_delete_count(app);
    if count > 0 {
        return subtasks::batch_delete_modal(i18n, base, count, close, Some(apply(Action::Delete)));
    }
    base
}
