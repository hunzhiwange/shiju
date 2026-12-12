mod execution;
#[cfg(test)]
pub(crate) mod persist;
mod projects;
mod updates;
mod wecom_delivery;

use crate::app::{App, Message};
use iced::Task;

use super::messages::SettingsMessage;

pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
    updates::update(app, message)
}

#[cfg(test)]
mod tests;
