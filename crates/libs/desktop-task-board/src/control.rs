//! 任务池操作菜单和员工工位视图。
mod helpers;
mod worktree_office;

use crate::message::TaskBoardMessage as Message;
use desktop_i18n::I18n;
use desktop_task_executor::executor::state::WorktreePoolSnapshot;
use desktop_ui_controls::system_settings_common::select::{menu_card_style, menu_option_style};
use iced::Element;
use iced::widget::{button, container, text};

pub fn build_actions_menu(locale: config_ui::DesktopLocale) -> Element<'static, Message> {
    let i18n = I18n::new(locale);
    let settings = button(text(i18n.__("看板设置")).size(12))
        .padding([7, 10])
        .style(|theme, status| menu_option_style(theme, status, false))
        .on_press(Message::OpenSettingsModal);
    container(settings).padding(6).style(menu_card_style).into()
}

pub fn build_employee_office<'a>(
    app: &ControlView<'a>,
    snapshot: Option<&'a WorktreePoolSnapshot>,
    loading: bool,
) -> Element<'a, Message> {
    worktree_office::build_employee_office(app, snapshot, loading)
}

pub struct ControlView<'a> {
    pub desktop_locale: config_ui::DesktopLocale,
    pub viewport_width: f32,
    pub task_board_tasks: &'a [desktop_task_model::Task],
    pub task_board_settings: &'a desktop_task_model::TaskBoardSettings,
    pub task_board_worktree_slot_recycle_in_flight: bool,
    pub agent_entries: Vec<desktop_task_model::agent_activity::AgentEntry<'a>>,
}

#[cfg(test)]
mod test_support;
