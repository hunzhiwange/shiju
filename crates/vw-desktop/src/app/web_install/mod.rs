pub use desktop_web_install::{Event, State};

use crate::app::message::ViewMessage;
use crate::app::{App, Message};
use iced::Task;

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    if matches!(&event, Event::Open) {
        app.navigation_panels.active_menu = None;
    }
    let (task, error) = desktop_web_install::update(
        &mut app.web_install,
        event,
        app.desktop_update.source,
        app.shutdown_requested,
        |path| async move {
            desktop_config::config_file_manager::open_gateway_directory(
                &crate::app::config::gateway_client_endpoint(),
                path.to_str().ok_or("无效的本机文件路径")?,
            ).await
        },
    );
    let task = task.map(|event| Message::View(Box::new(ViewMessage::WebInstall(event))));
    match error {
        Some(error) => Task::batch([task, app.show_message_toast(crate::app::state::ToastKind::Error, error)]),
        None => task,
    }
}
