use super::PreviewMessage;
use crate::app::{App, Message};
use iced::Task;

pub fn update(_app: &mut App, _message: PreviewMessage) -> Task<Message> {
    Task::none()
}
