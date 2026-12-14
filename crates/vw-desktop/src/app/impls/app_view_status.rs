use super::{App, Message};
use iced::Element;
pub(crate) use desktop_navigation::status_bar::STATUS_BAR_HEIGHT;

#[cfg(not(target_arch = "wasm32"))]
#[path = "app_update_ring.rs"]
mod app_update_ring;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use app_update_ring::with_install_confirmation;

pub(super) fn status_bar(app: &App) -> Element<'_, Message> {
    #[cfg(not(target_arch = "wasm32"))]
    let lsp_content = {
        let (tabs, active) = crate::app::message::preview::tab::documents(app);
        desktop_editor::status_bar::lsp_content(
            active, tabs, &app.preview_state.lsp_progress,
            app.spinner_frame, app.general_settings.desktop_locale, crate::app::i18n::editor::lsp_status(app),
        )
    };
    #[cfg(target_arch = "wasm32")]
    let lsp_content = iced::widget::Space::new().into();
    let notification = desktop_navigation::status_bar::notification_button(app.notification_state.notifications.len())
        .map(|_| Message::Notification(crate::app::message::NotificationMessage::ToggleExpanded));
    #[cfg(not(target_arch = "wasm32"))]
    let update = app_update_ring::view(app);
    #[cfg(target_arch = "wasm32")]
    let update = None;

    desktop_navigation::status_bar::view(
        if desktop_ui_controls::shiju_cloud_enabled() {
            crate::app::components::account_status::view(app)
        } else {
            iced::widget::Space::new().into()
        },
        desktop_ui_controls::shiju_cloud_enabled().then(|| crate::app::components::account_status::monthly_quota(app)).flatten(),
        update,
        lsp_content,
        #[cfg(not(target_arch = "wasm32"))]
        terminal_toggle_button(app),
        notification,
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn terminal_toggle_button(app: &App) -> Element<'static, Message> {
    use crate::app::{cli_workbench, i18n::I18n, message::ViewMessage, project_switcher};
    use desktop_assets::assets::Icon;
    use desktop_navigation::components::top_bar::widgets::icon_toggle_button_opt;
    use iced::widget::tooltip::Position;

    icon_toggle_button_opt(
        Icon::Terminal,
        I18n::new(app.general_settings.desktop_locale).__("切换终端"),
        Position::Top,
        cli_workbench::terminal_dock_visible(app),
        project_switcher::surface_idle(app)
            .then_some(Message::View(ViewMessage::ToggleTerminalPanel)),
    )
}

#[cfg(test)]
#[path = "app_view_status_tests.rs"]
mod app_view_status_tests;
