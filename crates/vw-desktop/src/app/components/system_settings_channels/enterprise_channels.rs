//! 通道领域视图的桌面消息适配。
#[cfg(test)]
pub(super) fn feishu_panel(app: &App) -> Element<'_, Message> { desktop_settings_channels::enterprise_channels::feishu_panel(super::view_state(app)).map(super::map_message) }
#[cfg(test)]
pub(super) fn dingtalk_panel(app: &App) -> Element<'_, Message> { desktop_settings_channels::enterprise_channels::dingtalk_panel(super::view_state(app)).map(super::map_message) }
#[cfg(test)]
pub(super) fn qq_panel(app: &App) -> Element<'_, Message> { desktop_settings_channels::enterprise_channels::qq_panel(super::view_state(app)).map(super::map_message) }
#[cfg(test)]
pub(super) fn wecom_panel(app: &App) -> Element<'_, Message> { desktop_settings_channels::enterprise_channels::wecom_panel(super::view_state(app)).map(super::map_message) }
#[cfg(test)]
pub(super) fn wechat_panel(app: &App) -> Element<'_, Message> { desktop_settings_channels::enterprise_channels::wechat_panel(super::view_state(app)).map(super::map_message) }

#[cfg(test)]
use crate::app::App;
#[cfg(test)]
use crate::app::Message;
#[cfg(test)]
use iced::Element;
