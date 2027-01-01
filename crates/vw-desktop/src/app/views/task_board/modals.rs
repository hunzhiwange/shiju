use crate::app::task::Task;
use crate::app::{App, Message};
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) mod quick_actions;

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) fn with_quick_actions<'a>(
    app: &'a App,
    base: iced::Element<'a, Message>,
) -> iced::Element<'a, Message> {
    quick_actions::view_overlay(app, base)
}

pub fn build_task_settings_modal(app: &App) -> iced::Element<'_, Message> {
    desktop_task_board::modals::build_task_settings_modal(
        desktop_task_board::modals::SettingsView {
            task_board_settings: &app.task_board.task_board_settings,
            task_board_settings_modal_tab: app.task_board.task_board_settings_modal_tab,
            desktop_locale: app.general_settings.desktop_locale,
            app_theme: &app.appearance.app_theme,
        },
        |msg| Message::TaskBoard(Box::new(msg)),
        |i18n, theme, title, description| {
            crate::app::components::system_settings_common::settings_group_heading_with_help(
                i18n,
                theme,
                title,
                description,
            )
        },
    )
}
pub fn build_context_menu(
    i18n: crate::app::i18n::I18n,
    task: Task,
) -> iced::Element<'static, Message> {
    desktop_task_board::modals::build_context_menu(i18n, task).map(|msg| Message::TaskBoard(Box::new(msg)))
}
#[cfg(test)]
#[path = "modals_tests.rs"]
pub(super) mod modals_tests;
