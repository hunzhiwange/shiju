//! 通道领域库的桌面消息适配。
#[cfg(test)]
pub(super) fn webhook_panel(app: &App) -> Element<'_, Message> { desktop_settings_channels::basic_channels::webhook_panel(super::view_state(app)).map(super::map_message) }

#[cfg(test)]
use crate::app::App;
#[cfg(test)]
use crate::app::Message;
#[cfg(test)]
use iced::Element;
