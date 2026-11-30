//! Complete channel page selection owned by the channel domain.
use crate::{
    ViewState, basic_channels, enterprise_channels, extended_channels, messages::Message, overview,
    state::ChannelsSettingsTab,
};
use iced::Element;
pub fn view(app: ViewState<'_>) -> Element<'_, Message> {
    view_with_heading(app, true)
}

pub fn embedded_view(app: ViewState<'_>) -> Element<'_, Message> {
    view_with_heading(app, false)
}

fn view_with_heading(app: ViewState<'_>, show_heading: bool) -> Element<'_, Message> {
    let selected_panel: Element<'_, Message> = match app.channels_settings.active_tab {
        ChannelsSettingsTab::Global => overview::global_settings_content(app),
        ChannelsSettingsTab::Webhook => basic_channels::webhook_panel(app),
        #[cfg(not(target_arch = "wasm32"))]
        ChannelsSettingsTab::Email => extended_channels::email_panel(app),
        #[cfg(target_arch = "wasm32")]
        ChannelsSettingsTab::Email => overview::global_settings_content(app),
        ChannelsSettingsTab::Feishu => enterprise_channels::feishu_panel(app),
        ChannelsSettingsTab::DingTalk => enterprise_channels::dingtalk_panel(app),
        ChannelsSettingsTab::Qq => enterprise_channels::qq_panel(app),
        ChannelsSettingsTab::WeCom => enterprise_channels::wecom_panel(app),
        ChannelsSettingsTab::WeComCron => enterprise_channels::wecom_cron_card(app),
        ChannelsSettingsTab::WeChat => enterprise_channels::wechat_panel(app),
    };

    overview::view(app, selected_panel, std::convert::identity, show_heading)
}
