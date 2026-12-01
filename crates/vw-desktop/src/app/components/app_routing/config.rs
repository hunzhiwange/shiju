use crate::app::{Message, state::AppsCatalogState};
pub(crate) fn overlay<'a>(
    i18n: desktop_i18n::I18n,
    catalog: &'a AppsCatalogState,
    base: iced::Element<'a, Message>,
) -> iced::Element<'a, Message> {
    desktop_apps_ui::app_routing::config::overlay(
        i18n,
        &catalog.routing,
        base,
        super::lifecycle::message,
    )
}
pub(crate) fn timeout_button(i18n: desktop_i18n::I18n, id: vw_api_app_identity::AppId) -> iced::Element<'static, Message> { desktop_apps_ui::app_routing::config::timeout_button(i18n, id).map(super::lifecycle::message) }
