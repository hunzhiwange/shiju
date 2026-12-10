use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_task_executor::executor::state::WorktreeSlotSnapshot;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::widget::{column, container, text};
use iced::{Element, Length};

use crate::control::ControlView;
use crate::message::TaskBoardMessage as Message;

use super::room_scene::build_worktree_card;
use super::summary::heading;
use super::{grid, panel_style};

pub(super) fn build_worktree_floor<'a>(
    app: &ControlView<'a>,
    active_slots: Vec<&'a WorktreeSlotSnapshot>,
    maintenance_slots: Vec<&'a WorktreeSlotSnapshot>,
) -> Element<'a, Message> {
    let mut floor = column![section(app, "任务办公区", Icon::Grid1x2, active_slots)].spacing(18);
    if !maintenance_slots.is_empty() {
        floor = floor.push(section(app, "运维修复间", Icon::Wrench, maintenance_slots));
    }
    floor.width(Length::Fill).into()
}

fn section<'a>(
    app: &ControlView<'a>,
    title: &'static str,
    icon: Icon,
    slots: Vec<&'a WorktreeSlotSnapshot>,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let columns = if app.viewport_width >= 960.0 {
        3
    } else if app.viewport_width >= 620.0 {
        2
    } else {
        1
    };
    let body = if slots.is_empty() {
        container(text(i18n.__("当前区域暂无工位")).size(13).style(settings_muted_text_style))
            .center_x(Length::Fill)
            .center_y(84)
            .style(panel_style)
            .into()
    } else {
        grid(slots.into_iter().map(|slot| build_worktree_card(app, slot)).collect(), columns)
    };
    column![heading(i18n.__(title), icon), body].spacing(10).width(Length::Fill).into()
}

#[cfg(test)]
#[path = "floor_tests.rs"]
mod floor_tests;
