//! Compose account, editor and notification domain views.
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
    let lsp_content = desktop_editor::status_bar::lsp_content(
        app.navigation_tabs.active_preview_path.as_deref(), &app.navigation_tabs.preview_tabs, &app.preview_state.lsp_progress,
        app.spinner_frame, app.general_settings.desktop_locale, crate::app::i18n::editor::lsp_status(app),
    );
    #[cfg(target_arch = "wasm32")]
    let lsp_content = iced::widget::Space::new().into();
    let notification = desktop_navigation::status_bar::notification_button(app.notification_state.notifications.len())
        .map(|_| Message::Notification(crate::app::message::NotificationMessage::ToggleExpanded));
    #[cfg(not(target_arch = "wasm32"))]
    let update = app_update_ring::view(app);
    #[cfg(target_arch = "wasm32")]
    let update = None;

    desktop_navigation::status_bar::view(
        crate::app::components::account_status::view(app),
        crate::app::components::account_status::monthly_quota(app),
        update,
        lsp_content,
        #[cfg(not(target_arch = "wasm32"))]
        project_terminal_button(app),
        notification,
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn project_terminal_button(app: &App) -> Element<'static, Message> {
    use crate::app::{Screen, i18n::I18n, project_switcher};
    use desktop_assets::assets::Icon;
    use desktop_ui_controls::system_settings_common::{icon_svg, rounded_action_btn_style};
    use iced::widget::{button, row, text};

    let label = I18n::new(app.general_settings.desktop_locale).__("项目终端");
    let icon = icon_svg(Icon::Terminal, 14.0).style(|theme: &iced::Theme, _| {
        iced::widget::svg::Style { color: Some(theme.palette().text) }
    });
    let active = app.navigation_tabs.screen == Screen::ProjectTerminal
        && !app.navigation_panels.show_system_settings;
    button(row![icon, text(label).size(12)].spacing(5).align_y(iced::Alignment::Center))
        .height(24)
        .padding([1, 8])
        .style(rounded_action_btn_style)
        .on_press_maybe((!active).then(|| project_switcher::terminal_entry_message(app)))
        .into()
}

#[cfg(test)]
#[path = "app_view_status_tests.rs"]
mod app_view_status_tests;
