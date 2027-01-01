use super::super::properties::{option_color, selected_label, value_label};
use super::{TextRow, discussion, display_author, event, muted, property_rows as ui, quiet_action};
use crate::app::components::system_settings::task_settings::{catalog, properties};
use crate::app::components::system_settings_common::{
    settings_divider, settings_text_editor, settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::message::{TaskBoardMessage, ViewMessage};
use crate::app::{App, Message};
use chrono::NaiveDate;
use desktop_assets::assets::Icon;
use desktop_task_board::detail::{Event, Field, PROPERTY_INPUT_ID};
use desktop_task_model::Task;
use desktop_ui_controls::text_editor_key_repeat::repeatable_text_editor_binding;
use iced::keyboard::{Key, key::Named};
use iced::widget::{Space, button, column, container, row, text, text_editor};
use iced::{Alignment, Element, Length, Theme};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskPropertyDto as Property, AgentSchedulerTaskPropertyKind as Kind,
    AgentSchedulerTaskPropertyValue as Value,
};

pub(super) fn visible<'a>(app: &'a App, task: &'a Task) -> impl Iterator<Item = &'a Property> {
    app.task_board
        .task_properties
        .iter()
        .filter(move |property| !property.archived || task.properties.contains_key(&property.id))
}

pub(super) fn add(app: &App, task: &Task, i18n: I18n, enabled: bool) -> Element<'static, Message> {
    ui::editor(
        app,
        Field::Properties,
        ui::value(ui::mark(Icon::Plus), i18n.__("添加属性"), true),
        enabled,
        213.0,
        || {
            let board = &app.task_board;
            let enabled = enabled && board.task_property_save_in_progress.is_none();
            let mut available =
                board.task_properties.iter().filter(|property| !property.archived).peekable();
            let items = if available.peek().is_some() {
                let choices = column(available.map(|property| {
                    let has_value =
                        board.task_board_draft.property_changes.get(&property.id).map_or_else(
                            || task.properties.contains_key(&property.id),
                            Option::is_some,
                        );
                    ui::choice(
                        ui::value(
                            ui::mark(properties::property_icon(property.icon)),
                            &property.name,
                            false,
                        ),
                        has_value,
                        enabled.then(|| event(Event::EditProperty(property.id.clone()))),
                    )
                }))
                .spacing(2);
                ui::options(choices, 323.0)
            } else {
                container(muted(i18n.__("项目暂无属性"))).padding([5, 9]).into()
            };
            column![
                items,
                settings_divider(),
                ui::choice(
                    ui::value(ui::mark(Icon::Sliders), i18n.__("管理任务属性"), false),
                    false,
                    Some(Message::View(Box::new(ViewMessage::OpenSystemSettingsTab(
                        desktop_settings_shell::SystemTab::TaskProperties,
                    )))),
                ),
            ]
            .spacing(4)
            .into()
        },
    )
}

pub(super) fn editor<'a>(
    app: &'a App,
    task: &'a Task,
    i18n: I18n,
    property: &'a Property,
    editable: bool,
    selected: &TextRow,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let stored = task.properties.get(&property.id);
    let pending = board.task_board_draft.property_changes.get(&property.id);
    let value = pending.map_or(stored, Option::as_ref);
    let enabled = editable && !property.archived && board.task_property_save_in_progress.is_none();
    let open = !property.archived
        && board.detail.editor == Some(Field::Custom)
        && board.detail.property_id.as_ref() == Some(&property.id);
    let anchor = ui::trigger(
        summary_with_selection(i18n, property, value, Some(selected)),
        enabled.then(|| {
            if open {
                event(Event::EditField(None))
            } else {
                event(Event::EditProperty(property.id.clone()))
            }
        }),
        open,
    );
    if open {
        ui::popup(anchor, picker(app, task, i18n, property, value, enabled), 274.0)
    } else {
        anchor
    }
}

pub(in crate::app::views::task_board) fn marker(
    property: &Property,
    id: &str,
) -> Element<'static, Message> {
    option_color(property, id)
        .map_or_else(|| ui::mark(Icon::Circle), |color| catalog::color_dot(color, 9.0))
}

fn pill<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding([3, 6])
        .style(|theme: &Theme| {
            let ink = theme.palette().text;
            container::Style::default().background(ink.scale_alpha(0.04)).border(iced::Border {
                color: ink.scale_alpha(0.13),
                width: 1.0,
                radius: 11.0.into(),
            })
        })
        .into()
}

fn member_pill<'a>(name: &str, label: Element<'a, Message>) -> Element<'a, Message> {
    pill(row![discussion::avatar_with_size(name, 16), label,].spacing(4).align_y(Alignment::Center))
}

pub(in crate::app::views::task_board) fn summary<'a>(
    i18n: I18n,
    property: &Property,
    value: Option<&Value>,
) -> Element<'a, Message> {
    summary_with_selection(i18n, property, value, None)
}

fn summary_with_selection<'a>(
    i18n: I18n,
    property: &Property,
    value: Option<&Value>,
    selected: Option<&TextRow>,
) -> Element<'a, Message> {
    let marked = |marker: Element<'static, Message>, label: String| match selected {
        Some(selected) => ui::selectable_value(selected, marker, label, false),
        None => ui::value(marker, label, false),
    };
    let label = |value: String| match selected {
        Some(selected) => selected.text(value, 12.0, Length::Shrink),
        None => text(value).size(12).wrapping(text::Wrapping::WordOrGlyph).into(),
    };
    match value {
        None => Space::new().height(16).into(),
        Some(Value::SingleSelect(id)) => {
            marked(marker(property, id), selected_label(i18n, Some(property), id))
        }
        Some(Value::MultiSelect(ids)) => row(ids
            .iter()
            .map(|id| {
                pill(
                    row![marker(property, id), label(selected_label(i18n, Some(property), id))]
                        .spacing(4)
                        .align_y(Alignment::Center),
                )
            })
            .collect::<Vec<_>>())
        .spacing(4)
        .wrap()
        .into(),
        Some(Value::Member(id)) => {
            let name = display_author(i18n, id);
            marked(discussion::avatar_with_size(name, 20), name.to_owned())
        }
        Some(Value::MultiMember(ids) | Value::TextList(ids) | Value::LinkList(ids)) => {
            let kind = property.kind;
            row(ids
                .iter()
                .map(|item| match kind {
                    Kind::LinkList => pill(
                        row![ui::mark(Icon::Link45Deg), label(item.clone())]
                            .spacing(4)
                            .align_y(Alignment::Center),
                    ),
                    Kind::MultiMember => {
                        let name = display_author(i18n, item);
                        member_pill(name, label(name.to_owned()))
                    }
                    _ => pill(label(item.clone())),
                })
                .collect::<Vec<_>>())
            .spacing(4)
            .wrap()
            .into()
        }
        Some(value) => marked(
            ui::mark(properties::property_icon(property.icon)),
            value_label(i18n, Some(property), value),
        ),
    }
}

pub(super) fn picker<'a>(
    app: &'a App,
    task: &'a Task,
    i18n: I18n,
    property: &'a Property,
    current: Option<&'a Value>,
    enabled: bool,
) -> Element<'a, Message> {
    let detail = &app.task_board.detail;
    picker_with_input(
        app,
        task,
        i18n,
        property,
        current,
        enabled,
        PickerInput {
            query: &detail.input,
            text: &detail.property_text,
            month: detail.calendar_month,
            input_id: PROPERTY_INPUT_ID,
            creator: detail.data.as_ref().and_then(|task| task.created_by.as_deref()),
            mixed: false,
        },
    )
}

pub(in crate::app::views::task_board) struct PickerInput<'a> {
    pub query: &'a str,
    pub text: &'a text_editor::Content,
    pub month: Option<NaiveDate>,
    pub input_id: &'static str,
    pub creator: Option<&'a str>,
    pub mixed: bool,
}

pub(in crate::app::views::task_board) fn valid_property_input(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Number(raw)) => raw.trim().parse::<serde_json::Number>().is_ok(),
        Some(Value::Link(raw)) => crate::app::message::task_board::attachment_link(raw).is_some(),
        _ => true,
    }
}

pub(in crate::app::views::task_board) fn picker_with_input<'a>(
    app: &'a App,
    task: &'a Task,
    i18n: I18n,
    property: &'a Property,
    current: Option<&'a Value>,
    enabled: bool,
    input: PickerInput<'a>,
) -> Element<'a, Message> {
    let change = |value| event(Event::PickProperty { field_id: property.id.clone(), value });
    let submit = || event(Event::SubmitPropertyInput(property.id.clone()));
    let unset = || {
        ui::choice(
            muted(i18n.__("未设置")),
            current.is_none() && !input.mixed,
            enabled.then(|| change(None)),
        )
    };
    match property.kind {
        Kind::SingleSelect | Kind::MultiSelect => {
            let multi: &[String] = match current {
                Some(Value::MultiSelect(ids)) => ids,
                _ => &[],
            };
            let mut choices = column![unset()].spacing(2);
            for option in &property.options {
                let id = &option.id;
                let selected = match current {
                    Some(Value::SingleSelect(current)) => current == id,
                    _ => multi.contains(id),
                };
                if option.archived && !selected {
                    continue;
                }
                let next = if property.kind == Kind::MultiSelect {
                    toggle(multi, id).map(Value::MultiSelect)
                } else {
                    Some(Value::SingleSelect(id.clone()))
                };
                choices = choices.push(ui::choice(
                    ui::value(
                        marker(property, id),
                        selected_label(i18n, Some(property), id),
                        false,
                    ),
                    selected,
                    enabled.then(|| change(next)),
                ));
            }
            ui::options(choices, 276.0)
        }
        Kind::Checkbox => column![
            unset(),
            ui::choice(
                text(i18n.__("是")).size(13),
                current == Some(&Value::Checkbox(true)),
                enabled.then(|| change(Some(Value::Checkbox(true))))
            ),
            ui::choice(
                text(i18n.__("否")).size(13),
                current == Some(&Value::Checkbox(false)),
                enabled.then(|| change(Some(Value::Checkbox(false))))
            ),
        ]
        .spacing(2)
        .into(),
        Kind::Date => {
            let date = match current {
                Some(Value::Date(day)) => day.parse().ok(),
                _ => None,
            };
            ui::calendar_picker_for_selection(
                i18n,
                input.month,
                (!input.mixed).then_some(date),
                i18n.__("未设置"),
                enabled.then(|| change(None)),
                |offset| event(Event::ShiftCalendar(offset)),
                |date| change(Some(Value::Date(date.to_string()))),
            )
        }
        Kind::Text => {
            let content = input.text;
            let input = settings_text_editor(content)
                .id(input.input_id)
                .height(78)
                .placeholder(i18n.__("输入文本"));
            let input = if enabled {
                let submit = submit();
                input.on_action(|action| event(Event::EditPropertyText(action))).key_binding(
                    repeatable_text_editor_binding(content, move |press| {
                        match press.key.as_ref() {
                            Key::Named(Named::Enter) if press.modifiers.is_empty() => {
                                Some(text_editor::Binding::Custom(submit.clone()))
                            }
                            _ => text_editor::Binding::from_key_press(press),
                        }
                    }),
                )
            } else {
                input
            };
            desktop_ui_controls::selectable_text::with_text_area_menu(i18n, content, input)
        }
        Kind::Number | Kind::Link => {
            let raw = match current {
                Some(Value::Number(raw) | Value::Link(raw)) => raw.as_str(),
                _ => "",
            };
            let numeric = property.kind == Kind::Number;
            let valid = valid_property_input(current);
            let draft = move |value| {
                TaskBoardMessage::EditingTaskPropertyChanged {
                    task_id: task.id.clone(),
                    field_id: property.id.clone(),
                    value,
                }
                .into()
            };
            let input =
                settings_text_input(if numeric { i18n.__("输入数字") } else { "https://…" }, raw)
                    .id(input.input_id)
                    .width(Length::Fill);
            let input =
                if enabled {
                    input
                        .on_input(move |raw| {
                            draft((!raw.trim().is_empty()).then(|| {
                                if numeric { Value::Number(raw) } else { Value::Link(raw) }
                            }))
                        })
                        .on_submit_maybe(valid.then(submit))
                } else {
                    input
                };
            if numeric {
                let rank = raw
                    .parse::<f64>()
                    .ok()
                    .filter(|rank| rank.is_finite())
                    .or_else(|| raw.is_empty().then_some(0.0));
                let step = |offset: f64, icon| {
                    button(ui::mark(icon)).padding([1, 4]).style(quiet_action).on_press_maybe(
                        rank.filter(|_| enabled)
                            .map(|rank| draft(Some(Value::Number((rank + offset).to_string())))),
                    )
                };
                row![
                    input,
                    column![step(1.0_f64, Icon::ChevronUp), step(-1.0_f64, Icon::ChevronDown)]
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into()
            } else {
                input.into()
            }
        }
        Kind::Member | Kind::MultiMember => {
            members(app, i18n, property.kind, current, enabled, change, unset(), input)
        }
        Kind::TextList | Kind::LinkList => {
            list(i18n, property.kind, current, enabled, change, input)
        }
    }
}

pub(in crate::app::views::task_board) fn toggle(items: &[String], id: &str) -> Option<Vec<String>> {
    let mut next = items.to_vec();
    if let Some(index) = next.iter().position(|item| item == id) {
        next.remove(index);
    } else {
        next.push(id.to_owned());
    }
    (!next.is_empty()).then_some(next)
}

fn members<'a>(
    app: &'a App,
    i18n: I18n,
    kind: Kind,
    current: Option<&'a Value>,
    enabled: bool,
    change: impl Fn(Option<Value>) -> Message,
    unset: Element<'a, Message>,
    input: PickerInput<'a>,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let selected: &[String] = match current {
        Some(Value::Member(id)) => std::slice::from_ref(id),
        Some(Value::MultiMember(ids)) => ids,
        _ => &[],
    };
    let candidates = board.work_viewer_id.as_deref().into_iter().chain(input.creator);
    member_picker(
        input.query,
        input.input_id,
        i18n,
        selected,
        candidates,
        enabled,
        Some(unset),
        |id| {
            if kind == Kind::MultiMember {
                change(toggle(selected, id).map(Value::MultiMember))
            } else {
                change(Some(Value::Member(id.to_owned())))
            }
        },
    )
}

fn member_picker<'a>(
    input_text: &str,
    input_id: &'static str,
    i18n: I18n,
    selected: &'a [String],
    candidates: impl Iterator<Item = &'a str>,
    enabled: bool,
    unset: Option<Element<'a, Message>>,
    choose: impl Fn(&str) -> Message,
) -> Element<'a, Message> {
    let query = input_text.trim();
    let search = query.to_lowercase();
    let member_ids = candidates
        .chain(selected.iter().map(String::as_str))
        .filter(|id| !id.is_empty())
        .collect::<std::collections::BTreeSet<_>>();
    let mut items = column(unset).spacing(2);
    for id in member_ids.into_iter().filter(|id| {
        display_author(i18n, id).to_lowercase().contains(&search)
            || id.to_lowercase().contains(&search)
    }) {
        let name = display_author(i18n, id);
        items = items.push(ui::choice(
            ui::value(discussion::avatar_with_size(name, 20), name, false),
            selected.iter().any(|member| member == id),
            enabled.then(|| choose(id)),
        ));
    }
    let input =
        settings_text_input(i18n.__("搜索成员"), input_text).id(input_id).width(Length::Fill);
    let input = if enabled { input.on_input(|text| event(Event::FieldInput(text))) } else { input };
    let input = if enabled && !query.is_empty() { input.on_submit(choose(query)) } else { input };
    column![input, ui::options(items, 229.0)].spacing(5).into()
}

fn list<'a>(
    i18n: I18n,
    kind: Kind,
    current: Option<&Value>,
    enabled: bool,
    change: impl Fn(Option<Value>) -> Message,
    input: PickerInput<'a>,
) -> Element<'a, Message> {
    let values: &[String] = match current {
        Some(Value::TextList(items) | Value::LinkList(items)) => items,
        _ => &[],
    };
    let links = kind == Kind::LinkList;
    let wrap = if links { Value::LinkList } else { Value::TextList };
    let mut items = column![].spacing(2);
    for (index, item) in values.iter().enumerate() {
        let mut next = values.to_vec();
        next.remove(index);
        let mut entry = row![
            text(item.clone()).size(13).width(Length::Fill).wrapping(text::Wrapping::WordOrGlyph)
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        if links {
            entry = entry.push(
                button(ui::mark(Icon::Link45Deg)).padding(5).style(quiet_action).on_press_maybe(
                    crate::app::message::task_board::attachment_link(item)
                        .map(|url| Message::View(Box::new(ViewMessage::OpenUrlExternal(url)))),
                ),
            );
        }
        entry = entry.push(
            button(ui::mark(Icon::X))
                .padding(5)
                .style(quiet_action)
                .on_press_maybe(enabled.then(|| change((!next.is_empty()).then(|| wrap(next))))),
        );
        items = items.push(container(entry).padding([2, 4]));
    }
    let draft = input.query;
    let can_add = enabled
        && !draft.trim().is_empty()
        && (!links || crate::app::message::task_board::attachment_link(draft).is_some());
    let add = can_add.then(|| event(Event::AppendPropertyItem(draft.to_owned())));
    let input = settings_text_input(if links { "https://…" } else { i18n.__("输入文本") }, draft)
        .id(input.input_id)
        .width(Length::Fill);
    let input = if enabled {
        let input = input.on_input(|text| event(Event::FieldInput(text)));
        if let Some(message) = add.clone() { input.on_submit(message) } else { input }
    } else {
        input
    };
    let entry = row![
        input,
        button(ui::mark(Icon::Plus)).padding(6).style(quiet_action).on_press_maybe(add)
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    if values.is_empty() {
        entry.into()
    } else {
        column![ui::options(items, 236.0), entry].spacing(5).into()
    }
}
