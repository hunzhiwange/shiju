use crate::app::{App, Message};
use desktop_task_board::control;

pub fn build_actions_menu(app: &App) -> iced::Element<'static, Message> {
    control::build_actions_menu(app.general_settings.desktop_locale).map(|msg| Message::TaskBoard(Box::new(msg)))
}

#[cfg(test)]
#[path = "control/integration_tests.rs"]
mod integration_tests;
