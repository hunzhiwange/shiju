use std::collections::BTreeMap;

use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_task_executor::executor::state::{
    WorktreePoolSnapshot, WorktreeSlotSnapshot, WorktreeState,
};
use desktop_task_model::TASK_AGENT_MAIN;
use desktop_task_model::agent_activity::agent_available;
use desktop_ui_controls::employee_desk::{DeskColors, employee_desk};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Row, column, container, row, scrollable};
use iced::{Alignment, Element, Length, Padding};

use crate::control::ControlView;
use crate::control::helpers::{employee_activity, slot_task};
use crate::message::TaskBoardMessage as Message;

use super::room_scene::{muted_line, status_badge};
use super::summary::heading;
use super::{GRID_GAP, HEADING_FONT, Tone, feature_style, panel_style};

struct OfficeEmployee<'a> {
    name: String,
    available: bool,
    work: Vec<&'a WorktreeSlotSnapshot>,
}

pub(super) fn employee_roster<'a>(
    app: &ControlView<'a>,
    snapshot: Option<&'a WorktreePoolSnapshot>,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let slots = snapshot.map_or(&[][..], |snapshot| snapshot.slots.as_slice());
    let width = (app.viewport_width / 3.6).clamp(156.0, 212.0).min(app.viewport_width);
    let roster = Row::with_children(
        employees(app, slots)
            .into_iter()
            .map(|(key, employee)| employee_card(app, &key, employee, width, snapshot.is_some())),
    )
    .spacing(GRID_GAP);
    let roster = scrollable(container(roster).padding(Padding::ZERO.bottom(7)))
        .width(Length::Fill)
        .direction(Direction::Horizontal(Scrollbar::new().width(4).scroller_width(4)));

    column![heading(i18n.__("数字员工办公室"), Icon::PersonCircle), roster]
        .spacing(10)
        .width(Length::Fill)
        .into()
}

fn employees<'a>(
    app: &ControlView<'a>,
    slots: &'a [WorktreeSlotSnapshot],
) -> Vec<(String, OfficeEmployee<'a>)> {
    let mut roster = BTreeMap::from([(
        TASK_AGENT_MAIN.to_owned(),
        OfficeEmployee {
            name: I18n::new(app.desktop_locale).__("主智能体").to_owned(),
            available: true,
            work: Vec::new(),
        },
    )]);
    for entry in &app.agent_entries {
        if config_agent::is_retired_builtin_agent_key(entry.key) {
            continue;
        }
        roster.entry(entry.key.to_owned()).or_insert_with(|| {
            let label = entry.label.trim();
            OfficeEmployee {
                name: if label.is_empty() { entry.key } else { label }.to_owned(),
                available: agent_available(entry.key, &app.agent_entries),
                work: Vec::new(),
            }
        });
    }

    for slot in slots.iter().filter(|slot| slot.state == WorktreeState::Busy) {
        let activity = employee_activity(app, slot);
        let Some(key) = activity.key else { continue };
        roster
            .entry(key)
            .or_insert_with(|| OfficeEmployee {
                name: activity.label,
                available: activity.available,
                work: Vec::new(),
            })
            .work
            .push(slot);
    }

    let mut roster = roster.into_iter().collect::<Vec<_>>();
    roster.sort_by_key(|(key, person)| {
        (person.work.is_empty(), key != TASK_AGENT_MAIN, !person.available)
    });
    roster
}

fn employee_card<'a>(
    app: &ControlView<'a>,
    key: &str,
    employee: OfficeEmployee<'a>,
    width: f32,
    has_snapshot: bool,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let working = !employee.work.is_empty();
    let (status, tone) = if working {
        ("工作中", Tone::Blue)
    } else if employee.available {
        (if has_snapshot { "在岗" } else { "可用" }, Tone::Green)
    } else {
        ("不可用", Tone::Muted)
    };
    let task_count = (employee.work.len() > 1).then(|| {
        let count =
            i18n.format("%u 个任务", &[employee.work.len().into()]).expect("valid task count");
        muted_line(count, 11.0)
    });
    let work = employee
        .work
        .iter()
        .find_map(|slot| slot_task(app, slot).map(crate::board::task_title))
        .or_else(|| {
            let id = employee.work.iter().find_map(|slot| slot.leased_task_id.as_deref())?;
            Some(i18n.format("任务 %s", &[id.into()]).expect("valid task label"))
        });
    let scene = container(employee_desk(
        key,
        key == TASK_AGENT_MAIN,
        116.0,
        working,
        false,
        move |theme| {
            let palette = theme.extended_palette();
            DeskColors {
                signal: tone.color(theme),
                muted: palette.background.base.text.scale_alpha(0.65),
                header: palette.background.base.color,
                surface: palette.background.weak.color,
                border: palette.background.base.text.scale_alpha(0.32),
            }
        },
    ))
    .width(Length::Fill)
    .style(move |theme| feature_style(theme, tone));
    container(
        column![
            SingleLineLabel::new(employee.name, 14.0).font(HEADING_FONT),
            row![status_badge(i18n.__(status), tone), task_count]
                .spacing(6)
                .align_y(Alignment::Center),
            scene,
            container(column![work.map(|title| muted_line(title, 12.0))]).height(16),
        ]
        .spacing(6),
    )
    .width(width)
    .padding(9)
    .style(move |theme| {
        let mut style = panel_style(theme);
        if working {
            style.border.color = tone.color(theme).scale_alpha(0.46);
        }
        style
    })
    .into()
}

#[cfg(test)]
#[path = "roster_tests.rs"]
mod tests;
