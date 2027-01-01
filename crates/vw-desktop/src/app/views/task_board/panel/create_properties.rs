use super::{event, menu_item, notice, search, ui};
use crate::app::components::system_settings::task_settings::properties as catalog;
use crate::app::components::system_settings_common::{
    rounded_action_btn_style, settings_divider, settings_text_editor,
};
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use chrono::NaiveDate;
use desktop_assets::assets::Icon;
use desktop_task_board::creation::{Event, INPUT_ID};
use iced::widget::{button, column, row, text};
use iced::{Alignment, Element, Length};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskPropertyDto as Property, AgentSchedulerTaskPropertyKind as Kind,
    AgentSchedulerTaskPropertyValue as Value,
};

use super::super::super::detail::{
    custom_properties as detail, discussion::avatar_with_size, display_author,
};
use super::super::super::properties::{selected_label, value_label};

pub(super) fn menu(app: &App, i18n: I18n) -> Element<'_, Message> {
    let create = &app.task_board.create;
    let mut choices = column![].spacing(2);
    for property in create.properties.iter().filter(|property| !property.archived) {
        let selected = app
            .task_board
            .task_board_draft
            .property_changes
            .get(&property.id)
            .is_some_and(Option::is_some);
        choices = choices.push(ui::choice(
            ui::value(ui::mark(catalog::property_icon(property.icon)), &property.name, false),
            selected,
            Some(event(Event::EditProperty(property.id.clone()))),
        ));
    }
    if !create.properties.is_empty() {
        choices = choices.push(settings_divider());
    }
    choices = choices.push(notice(i18n.__("新建属性")));
    for kind in catalog::KINDS {
        choices = choices.push(menu_item(
            Icon::Plus,
            catalog::kind_label(i18n, kind),
            Some(event(Event::CreateProperty(kind))),
        ));
    }
    column![
        ui::options(choices, 324.0),
        settings_divider(),
        menu_item(Icon::Gear, i18n.__("管理任务属性"), Some(event(Event::ManageProperties))),
    ]
    .spacing(4)
    .into()
}

pub(super) fn property_caption(i18n: I18n, property: &Property, value: &Value) -> String {
    format!("{} · {}", property.name, value_label(i18n, Some(property), value))
}

pub(super) fn value_picker<'a>(
    app: &'a App,
    i18n: I18n,
    property: &'a Property,
) -> Element<'a, Message> {
    let create = &app.task_board.create;
    let current =
        app.task_board.task_board_draft.property_changes.get(&property.id).and_then(Option::as_ref);
    let change = |value| event(Event::SetProperty(property.id.clone(), value));
    let unset =
        || ui::choice(text(i18n.__("未设置")).size(13), current.is_none(), Some(change(None)));
    let body = match property.kind {
        Kind::SingleSelect | Kind::MultiSelect => {
            let selected: &[String] = match current {
                Some(Value::SingleSelect(id)) => std::slice::from_ref(id),
                Some(Value::MultiSelect(ids)) => ids,
                _ => &[],
            };
            let mut choices = column![unset()].spacing(2);
            for option in &property.options {
                let checked = selected.contains(&option.id);
                if option.archived && !checked {
                    continue;
                }
                let next = if property.kind == Kind::MultiSelect {
                    detail::toggle(selected, &option.id).map(Value::MultiSelect)
                } else {
                    Some(Value::SingleSelect(option.id.clone()))
                };
                choices = choices.push(ui::choice(
                    ui::value(
                        detail::marker(property, &option.id),
                        selected_label(i18n, Some(property), &option.id),
                        false,
                    ),
                    checked,
                    Some(change(next)),
                ));
            }
            ui::options(choices, 276.0)
        }
        Kind::Checkbox => {
            let choices = [("是", true), ("否", false)].map(|(label, value)| {
                ui::choice(
                    text(i18n.__(label)).size(13),
                    current == Some(&Value::Checkbox(value)),
                    Some(change(Some(Value::Checkbox(value)))),
                )
            });
            column![unset()].extend(choices).spacing(2).into()
        }
        Kind::Date => {
            let date = match current {
                Some(Value::Date(raw)) => raw.parse::<NaiveDate>().ok(),
                _ => None,
            };
            ui::calendar_picker(
                i18n,
                create.calendar_month,
                date,
                i18n.__("未设置"),
                Some(change(None)),
                |offset| event(Event::ShiftCalendar(offset)),
                |date| change(Some(Value::Date(date.to_string()))),
            )
        }
        Kind::Text => {
            let raw = create.property_text.text();
            let value = (!raw.trim().is_empty()).then_some(Value::Text(raw));
            column![
                desktop_ui_controls::selectable_text::with_text_area_menu(
                    i18n, &create.property_text,
                    settings_text_editor(&create.property_text)
                        .id(INPUT_ID)
                        .height(82)
                        .placeholder(i18n.__("输入文本"))
                        .on_action(|action| event(Event::EditPropertyText(action))),
                ),
                row![unset(), save_button(i18n, Some(change(value)))]
                    .spacing(4)
                    .align_y(Alignment::Center),
            ]
            .spacing(5)
            .into()
        }
        Kind::Number | Kind::Link => {
            let raw = create.input.trim();
            let numeric = property.kind == Kind::Number;
            let valid = raw.is_empty()
                || if numeric {
                    raw.parse::<serde_json::Number>().is_ok()
                } else {
                    crate::app::message::task_board::attachment_link(raw).is_some()
                };
            let save = valid.then(|| {
                change((!raw.is_empty()).then(|| {
                    if numeric {
                        Value::Number(raw.to_owned())
                    } else {
                        Value::Link(raw.to_owned())
                    }
                }))
            });
            column![
                search(if numeric { i18n.__("输入数字") } else { "https://…" }, &create.input)
                    .on_submit_maybe(save.clone()),
                row![unset(), save_button(i18n, save)].spacing(4).align_y(Alignment::Center),
            ]
            .spacing(5)
            .into()
        }
        Kind::Member | Kind::MultiMember => {
            member_picker(app, i18n, property.kind, current, change, unset())
        }
        Kind::TextList | Kind::LinkList => list_picker(app, i18n, property.kind, current, change),
    };
    column![text(&property.name).size(13), body].spacing(5).into()
}

fn member_picker<'a>(
    app: &'a App,
    i18n: I18n,
    kind: Kind,
    current: Option<&Value>,
    change: impl Fn(Option<Value>) -> Message,
    unset: Element<'a, Message>,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let selected: &[String] = match current {
        Some(Value::Member(id)) => std::slice::from_ref(id),
        Some(Value::MultiMember(ids)) => ids,
        _ => &[],
    };
    let query = board.create.input.trim();
    let normalized = query.to_lowercase();
    let members = board
        .work_viewer_id
        .as_deref()
        .into_iter()
        .chain(board.create.candidate_tasks.iter().map(|task| task.assignee.as_str()))
        .chain(selected.iter().map(String::as_str))
        .filter(|id| !id.trim().is_empty())
        .collect::<std::collections::BTreeSet<_>>();
    let choose = |id: &str| {
        if kind == Kind::MultiMember {
            change(detail::toggle(selected, id).map(Value::MultiMember))
        } else {
            change(Some(Value::Member(id.to_owned())))
        }
    };
    let mut items = column![unset].spacing(2);
    for id in members {
        let name = display_author(i18n, id);
        if name.to_lowercase().contains(&normalized) || id.to_lowercase().contains(&normalized) {
            items = items.push(ui::choice(
                ui::value(avatar_with_size(name, 20), name, false),
                selected.iter().any(|member| member == id),
                Some(choose(id)),
            ));
        }
    }
    column![
        search(i18n.__("搜索成员"), &board.create.input)
            .on_submit_maybe((!query.is_empty()).then(|| choose(query))),
        ui::options(items, 229.0),
    ]
    .spacing(5)
    .into()
}

fn list_picker<'a>(
    app: &'a App,
    i18n: I18n,
    kind: Kind,
    current: Option<&Value>,
    change: impl Fn(Option<Value>) -> Message,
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
        items = items.push(
            row![
                text(item.clone())
                    .size(13)
                    .width(Length::Fill)
                    .wrapping(text::Wrapping::WordOrGlyph),
                button(ui::mark(Icon::X))
                    .padding(6)
                    .style(rounded_action_btn_style)
                    .on_press(change((!next.is_empty()).then(|| wrap(next)))),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }
    let input = &app.task_board.create.input;
    let raw = input.trim();
    let add = (!raw.is_empty()
        && (!links || crate::app::message::task_board::attachment_link(raw).is_some()))
    .then(|| {
        let mut next = values.to_vec();
        next.push(raw.to_owned());
        change(Some(wrap(next)))
    });
    column![
        ui::options(items, 215.0),
        row![
            search(if links { "https://…" } else { i18n.__("输入文本") }, input)
                .on_submit_maybe(add.clone()),
            button(ui::mark(Icon::Plus))
                .padding(6)
                .style(rounded_action_btn_style)
                .on_press_maybe(add),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    ]
    .spacing(5)
    .into()
}

fn save_button<'a>(i18n: I18n, message: Option<Message>) -> Element<'a, Message> {
    button(text(i18n.__("保存")).size(13))
        .padding([6, 10])
        .style(rounded_action_btn_style)
        .on_press_maybe(message)
        .into()
}
