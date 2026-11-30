//! 通道领域视图的桌面消息适配。
#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
pub(super) fn email_panel(app: &App) -> Element<'_, Message> { desktop_settings_channels::extended_channels::email_panel(super::view_state(app)).map(super::map_message) }

#[cfg(test)]
use crate::app::App;
#[cfg(test)]
use crate::app::Message;
#[cfg(test)]
use iced::Element;
