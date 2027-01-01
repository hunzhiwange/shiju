use crate::app::task::Task;
use crate::app::{App, Message};
#[allow(dead_code)]
pub fn build_task_logs_modal<'a>(app: &'a App, task: &'a Task) -> iced::Element<'a, Message> {
    desktop_task_board::panel::logs_modal::build_task_logs_modal_content(
        crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        task,
    )
    .map(|msg| Message::TaskBoard(Box::new(msg)))
}
