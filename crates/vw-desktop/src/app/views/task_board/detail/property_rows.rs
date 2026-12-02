use super::{discussion, display_author, event, muted, muted_icon, quiet_action};
use crate::app::components::system_settings::task_settings::catalog;
use crate::app::components::system_settings_common::{
    icon_svg, settings_divider, settings_muted_text_style, settings_panel_style,
    settings_text_input,
};
use crate::app::i18n::{I18n, tasks::status_label};
use crate::app::message::ViewMessage;
use crate::app::{App, Message};
use chrono::{Datelike, Local, NaiveDate};
use desktop_assets::assets::Icon;
use desktop_settings_cron::system_settings_cron::{CalendarSelection, calendar_month};
use desktop_task_board::board::task_status_marker;
use desktop_task_board::detail::{Event, Field, PROPERTY_INPUT_ID};
use desktop_task_board::work_views::WorkPriorityLevel;
use desktop_task_model::{Task, TaskStatus, TaskWorkflow};
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use iced::widget::{Column, Space, button, column, container, row, scrollable, stack, text};
use iced::{Alignment, Color, Element, Length, Theme};
use vw_api_agent_scheduler::AgentSchedulerTaskLabelDto;

pub(in crate::app::views::task_board) fn mark(icon: Icon) -> Element<'static, Message> {
    icon_svg(icon, 14.0).style(muted_icon).into()
}

pub(in crate::app::views::task_board) fn value<'a>(
    marker: impl Into<Element<'a, Message>>,
    label: impl Into<String>,
    placeholder: bool,
) -> Element<'a, Message> {
    let text = text(label.into()).size(13).wrapping(text::Wrapping::WordOrGlyph);
    row![
        container(marker).width(20).align_x(Alignment::Center),
        if placeholder { text.style(settings_muted_text_style) } else { text }
    ]
    .spacing(7)
    .align_y(Alignment::Center)
    .into()
}

pub(super) fn trigger<'a>(
    content: impl Into<Element<'a, Message>>,
    message: Option<Message>,
    open: bool,
) -> Element<'a, Message> {
    button(container(content).width(Length::Fill).align_y(Alignment::Center))
        .width(Length::Fill)
        .padding([5, 7])
        .style(move |theme: &Theme, status| {
            let mut style = quiet_action(theme, status);
            if open {
                style.background = Some(theme.palette().text.scale_alpha(0.05).into());
            }
            style
        })
        .on_press_maybe(message)
        .into()
}

pub(super) fn popup<'a>(
    trigger: Element<'a, Message>,
    body: impl Into<Element<'a, Message>>,
    width: f32,
) -> Element<'a, Message> {
    picker_popup(trigger, body, width, event(Event::EditField(None)), false)
}

pub(in crate::app::views::task_board) fn picker_popup<'a>(
    trigger: Element<'a, Message>,
    body: impl Into<Element<'a, Message>>,
    width: f32,
    close: Message,
    prefer_above: bool,
) -> Element<'a, Message> {
    let popup = BelowOverlay::new(
        trigger,
        container(body).width(width).padding(6).style(|theme| {
            let mut style = settings_panel_style(theme);
            style.border.radius = 10.0.into();
            style.shadow = iced::Shadow {
                color: Color::BLACK.scale_alpha(0.17),
                offset: iced::Vector::new(0.0, 6.0),
                blur_radius: 18.0,
            };
            style
        }),
    )
    .show(true)
    .within_window()
    .align_right(!prefer_above)
    .gap(4.0)
    .dismiss_on_escape()
    .on_close(close);
    if prefer_above { popup.prefer_above().into() } else { popup.into() }
}

pub(in crate::app::views::task_board) fn choice<'a>(
    content: impl Into<Element<'a, Message>>,
    selected: bool,
    message: Option<Message>,
) -> Element<'a, Message> {
    let check: Element<'_, Message> =
        if selected { mark(Icon::Check) } else { Space::new().width(14).into() };
    button(
        row![container(content).width(Length::Fill), check].spacing(6).align_y(Alignment::Center),
    )
    .padding([5, 9])
    .width(Length::Fill)
    .style(quiet_action)
    .on_press_maybe(message)
    .into()
}

pub(in crate::app::views::task_board) fn options<'a>(items: Column<'a, Message>, max_height: f32) -> Element<'a, Message> {
    container(scrollable(items.padding([0, 7])).height(Length::Shrink).direction(
        scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4)),
    ))
    .max_height(max_height)
    .into()
}

pub(super) fn editor<'a>(
    app: &App,
    target: Field,
    content: impl Into<Element<'a, Message>>,
    enabled: bool,
    popup_width: f32,
    body: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let open = app.task_board.detail.editor == Some(target);
    let anchor =
        trigger(content, enabled.then(|| event(Event::EditField((!open).then_some(target)))), open);
    if open { popup(anchor, body(), popup_width) } else { anchor }
}

fn search<'a>(placeholder: &str, query: &str) -> iced::widget::TextInput<'a, Message> {
    settings_text_input(placeholder, query)
        .id(PROPERTY_INPUT_ID)
        .on_input(|text| event(Event::FieldInput(text)))
        .width(Length::Fill)
}

pub(super) fn status<'a>(
    app: &'a App,
    i18n: I18n,
    task: &'a Task,
    workflow: Option<&TaskWorkflow>,
    editable: bool,
) -> Element<'a, Message> {
    editor(
        app,
        Field::Status,
        status_value(i18n, task.status, workflow),
        editable && workflow.is_some(),
        236.0,
        || {
            let input = &app.task_board.detail.input;
            column![
                search(i18n.__("搜索状态"), input),
                status_options(i18n, task.status, workflow, input, |status| {
                    editable.then(|| event(Event::PickStatus(status)))
                }),
            ]
            .spacing(6)
            .into()
        },
    )
}

fn workflow_status_label(i18n: I18n, status: TaskStatus, workflow: Option<&TaskWorkflow>) -> String {
    workflow.and_then(|workflow| workflow.status_definition(status)).map_or_else(
        || status_label(i18n, status),
        |definition| {
            if matches!(status, TaskStatus::Custom(_)) {
                definition.label.clone()
            } else {
                i18n.__(&definition.label).to_owned()
            }
        },
    )
}

pub(in crate::app::views::task_board) fn status_value(
    i18n: I18n,
    status: TaskStatus,
    workflow: Option<&TaskWorkflow>,
) -> Element<'static, Message> {
    value(task_status_marker(status), workflow_status_label(i18n, status, workflow), false)
}

pub(in crate::app::views::task_board) fn status_options<'a>(
    i18n: I18n,
    current: TaskStatus,
    workflow: Option<&TaskWorkflow>,
    input: &str,
    on_pick: impl Fn(TaskStatus) -> Option<Message>,
) -> Element<'a, Message> {
    let query = input.trim().to_lowercase();
    let choices = workflow
        .into_iter()
        .flat_map(|workflow| &workflow.statuses)
        .filter_map(|definition| {
            let status = definition.status;
            let name = workflow_status_label(i18n, status, workflow);
            (definition.enabled && name.to_lowercase().contains(&query)).then(|| {
                choice(value(task_status_marker(status), name, false), current == status, on_pick(status))
            })
        })
        .collect::<Vec<_>>();
    if choices.is_empty() {
        options(column![container(muted(i18n.__("无匹配选项"))).padding([6, 9])], 292.0)
    } else {
        options(column(choices).spacing(2), 292.0)
    }
}

pub(super) fn assignee<'a>(
    app: &'a App,
    i18n: I18n,
    current: &'a str,
    editable: bool,
) -> Element<'a, Message> {
    editor(app, Field::Assignee, assignee_value(i18n, current), editable, 250.0, || {
        let input = &app.task_board.detail.input;
        let choices = assignee_options(app, &app.task_board.task_board_tasks, i18n, current, input, |id| {
            editable.then(|| {
                if id.is_empty() {
                    event(Event::ClearField)
                } else {
                    event(Event::PickField(Field::Assignee, id))
                }
            })
        });
        let input = search(i18n.__("搜索负责人"), input);
        let input = if editable { input.on_submit(event(Event::SaveField)) } else { input };
        column![input, choices].spacing(6).into()
    })
}

pub(in crate::app::views::task_board) fn assignee_value(
    i18n: I18n,
    current: &str,
) -> Element<'static, Message> {
    if current.trim().is_empty() {
        value(mark(Icon::Person), i18n.__("未分配"), true)
    } else {
        let name = display_author(i18n, current);
        value(discussion::avatar_with_size(name, 20), name, false)
    }
}

pub(in crate::app::views::task_board) fn assignee_options<'a>(
    app: &App,
    candidates: &[Task],
    i18n: I18n,
    current: &str,
    input: &str,
    on_pick: impl Fn(String) -> Option<Message>,
) -> Element<'a, Message> {
    let query = input.trim().to_lowercase();
    let matches = |name: &str| display_author(i18n, name).to_lowercase().contains(&query);
    let known_agents = app
        .agents_settings
        .entries
        .iter()
        .map(|entry| entry.label.as_str())
        .filter(|name| !name.trim().is_empty())
        .collect::<std::collections::BTreeSet<_>>();
    let names = candidates
        .iter()
        .map(|task| task.assignee.as_str())
        .chain(app.task_board.work_viewer_id.as_deref())
        .chain(std::iter::once(current))
        .filter(|name| !name.trim().is_empty() && !known_agents.contains(name) && matches(name))
        .collect::<std::collections::BTreeSet<_>>();
    let mut items = column![choice(
        assignee_value(i18n, ""),
        current.trim().is_empty(),
        on_pick(String::new()),
    )]
    .spacing(2);
    let agent_names = known_agents.iter().copied().filter(|name| matches(name)).collect::<Vec<_>>();
    for (heading, entries) in [
        (i18n.__("成员"), names.into_iter().collect::<Vec<_>>()),
        (i18n.__("智能体"), agent_names),
    ] {
        if !entries.is_empty() {
            items = items.push(container(muted(heading)).padding([6, 9]));
        }
        for id in entries {
            items = items.push(choice(assignee_value(i18n, id), current == id, on_pick(id.to_owned())));
        }
    }
    options(items, 285.0)
}

pub(super) fn priority(
    app: &App,
    i18n: I18n,
    current: u32,
    editable: bool,
) -> Element<'static, Message> {
    editor(app, Field::Priority, priority_value(i18n, current), editable, 204.0, || {
        let input = search(i18n.__("输入数字"), &app.task_board.detail.input);
        let input = if editable && app.task_board.detail.input.trim().parse::<u32>().is_ok() {
            input.on_submit(event(Event::SaveField))
        } else {
            input
        };
        priority_options(i18n, current, |rank| {
            editable.then(|| event(Event::PickField(Field::Priority, rank.to_string())))
        })
        .push(settings_divider())
        .push(input)
        .into()
    })
}

pub(in crate::app::views::task_board) fn priority_value(
    i18n: I18n,
    priority: u32,
) -> Element<'static, Message> {
    let level = WorkPriorityLevel::for_priority(priority);
    value(super::super::work_filter_picker::priority_marker(level), i18n.__(level.label()), false)
}

pub(in crate::app::views::task_board) fn priority_options<'a>(
    i18n: I18n,
    current: u32,
    on_pick: impl Fn(u32) -> Option<Message>,
) -> Column<'a, Message> {
    let level = WorkPriorityLevel::for_priority(current);
    column(WorkPriorityLevel::ALL.into_iter().zip([999, 100, 250, 500, 750]).map(|(candidate, rank)| {
        let rank = if candidate == level { current } else { rank };
        choice(priority_value(i18n, rank), level == candidate, on_pick(rank))
    }))
    .spacing(2)
}

pub(super) fn calendar<'a>(
    app: &App,
    i18n: I18n,
    date: Option<NaiveDate>,
    empty: &str,
    clear: Option<Message>,
    pick: impl Fn(NaiveDate) -> Message,
) -> Element<'a, Message> {
    calendar_picker(i18n, app.task_board.detail.calendar_month, date, empty, clear, |offset| {
        event(Event::ShiftCalendar(offset))
    }, pick)
}

pub(in crate::app::views::task_board) fn calendar_picker<'a>(
    i18n: I18n,
    month: Option<NaiveDate>,
    date: Option<NaiveDate>,
    empty: &str,
    clear: Option<Message>,
    shift: impl Fn(i32) -> Message,
    pick: impl Fn(NaiveDate) -> Message,
) -> Element<'a, Message> {
    let today = Local::now().date_naive();
    column![
        choice(
            text(empty.to_owned()).size(13).style(settings_muted_text_style),
            date.is_none(),
            clear
        ),
        settings_divider(),
        calendar_month(i18n, month.unwrap_or(today), CalendarSelection { today, start: date, end: date }, shift, pick),
    ]
    .spacing(6)
    .into()
}

pub(super) fn date(
    app: &App,
    i18n: I18n,
    raw: Option<&str>,
    target: Field,
    editable: bool,
    mark_overdue: bool,
) -> Element<'static, Message> {
    let date = raw.and_then(|day| day.parse::<NaiveDate>().ok());
    let overdue = mark_overdue
        && target == Field::DueDate
        && date.is_some_and(|date| date < Local::now().date_naive());
    let empty =
        i18n.__(if target == Field::DueDate { "无截止日期" } else { "无开始日期" });
    let label = date.map_or_else(
        || raw.unwrap_or(empty).to_owned(),
        |date| {
            if date.year() == Local::now().year() {
                i18n.format("%u月%u日", &[date.month().into(), date.day().into()])
                    .unwrap_or_else(|_| date.to_string())
            } else {
                date.to_string()
            }
        },
    );
    let unset = raw.is_none();
    let summary = row![
        container(mark(Icon::Calendar)).width(20).align_x(Alignment::Center),
        text(label).size(13).style(move |theme: &Theme| {
            if overdue {
                text::Style { color: Some(theme.extended_palette().danger.base.color) }
            } else if unset {
                settings_muted_text_style(theme)
            } else {
                text::Style::default()
            }
        }),
    ]
    .spacing(7)
    .align_y(Alignment::Center);
    editor(app, target, summary, editable, 252.0, || {
        calendar(app, i18n, date, empty, editable.then(|| event(Event::ClearField)), move |date| {
            event(Event::PickField(target, date.to_string()))
        })
    })
}

pub(in crate::app::views::task_board) fn label_color(label: &AgentSchedulerTaskLabelDto) -> Color {
    catalog::palette_color(&label.color)
        .or_else(|| {
            let value = u32::from_str_radix(label.color.strip_prefix('#')?, 16).ok()?;
            Some(Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8))
        })
        .unwrap_or(Color::from_rgb8(74, 119, 220))
}

pub(super) fn labels<'a>(
    app: &'a App,
    i18n: I18n,
    task: &'a Task,
    editable: bool,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let enabled = editable && board.task_label_save_in_progress.is_none();
    let selected = board.task_board_draft.label_ids.as_ref().unwrap_or(&task.label_ids);
    let open = board.detail.editor == Some(Field::Labels);
    let toggle = || enabled.then(|| event(Event::EditField((!open).then_some(Field::Labels))));
    let chips = board
        .task_labels
        .iter()
        .filter(|tag| selected.contains(&tag.id))
        .map(|tag| {
            const REMOVE_BUTTON_WIDTH: f32 = 18.0;

            let color = label_color(tag);
            let label = button(SingleLineLabel::new(tag.name.clone(), 12.0).shrink())
                .padding(3)
                .style(quiet_action)
                .on_press_maybe(toggle());
            let remove_action =
                enabled.then(|| event(Event::SetLabel { id: tag.id.clone(), selected: false }));
            let remove = discussion::with_tooltip(
                button(icon_svg(Icon::X, 12.0).style(muted_icon))
                    .width(REMOVE_BUTTON_WIDTH)
                    .padding(3)
                    .style(quiet_action)
                    .on_press_maybe(remove_action),
                i18n.__("移除标签"),
            );
            // 长标签省略文字时仍给移除按钮留出空间。
            container(stack![
                container(label).padding(iced::padding::right(REMOVE_BUTTON_WIDTH)),
                container(remove).align_right(Length::Fill).center_y(Length::Fill),
            ])
            .padding([0, 1])
            .style(move |theme: &Theme| {
                container::Style::default()
                    .background(color.scale_alpha(0.16))
                    .color(theme.palette().text)
                    .border(iced::border::rounded(12.0))
            })
            .into()
        })
        .collect::<Vec<Element<'_, Message>>>();
    let anchor: Element<'a, Message> = if chips.is_empty() {
        trigger(value(mark(Icon::Plus), i18n.__("添加标签"), true), toggle(), open)
    } else {
        let add = discussion::with_tooltip(
            button(mark(Icon::Plus)).padding(4).style(quiet_action).on_press_maybe(toggle()),
            i18n.__("添加标签"),
        );
        container(row(chips).push(add).spacing(4).align_y(Alignment::Center).wrap())
            .width(Length::Fill)
            .padding(iced::Padding::new(4.0).left(7).right(0))
            .into()
    };
    if !open {
        return anchor;
    }
    let body = {
        let input = &board.detail.input;
        let add = (enabled && can_create_label(&board.task_labels, input))
            .then(|| event(Event::CreateLabel));
        let items = label_choices(i18n, &board.task_labels, selected, input, add.clone(), |id, selected| {
            enabled.then(|| event(Event::SetLabel { id, selected }))
        });
        column![
            search(i18n.__("查找或创建标签"), input).on_submit_maybe(add),
            options(items, 245.0),
            settings_divider(),
            choice(
                value(mark(Icon::Sliders), i18n.__("管理任务标签"), false),
                false,
                Some(Message::View(ViewMessage::OpenSystemSettingsTab(
                    desktop_settings_shell::SystemTab::TaskLabels
                ))),
            ),
        ]
        .spacing(5)
    };
    popup(anchor, body, 248.0)
}


pub(in crate::app::views::task_board) fn can_create_label(
    labels: &[AgentSchedulerTaskLabelDto],
    input: &str,
) -> bool {
    let query = input.trim().to_lowercase();
    !query.is_empty() && !labels.iter().any(|label| label.name.to_lowercase() == query)
}

pub(in crate::app::views::task_board) fn label_choices<'a>(
    i18n: I18n,
    labels: &[AgentSchedulerTaskLabelDto],
    selected: &[String],
    input: &str,
    add: Option<Message>,
    on_pick: impl Fn(String, bool) -> Option<Message>,
) -> Column<'a, Message> {
    let query = input.trim().to_lowercase();
    let mut choices = Vec::new();
    for label in labels {
        let checked = selected.contains(&label.id);
        if (!label.archived || checked) && label.name.to_lowercase().contains(&query) {
            choices.push(choice(
                value(catalog::color_dot(label_color(label), 9.0), &label.name, false),
                checked,
                on_pick(label.id.clone(), !checked),
            ));
        }
    }
    if let Some(add) = add {
        choices.push(choice(
            value(mark(Icon::Plus), format!("{} · {}", i18n.__("新建标签"), input.trim()), false),
            false,
            Some(add),
        ));
    }
    if choices.is_empty() {
        column![container(muted(i18n.__("无匹配选项"))).padding([6, 9])]
    } else {
        column(choices).spacing(2)
    }
}
