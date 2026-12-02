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
    use crate::app::{i18n::I18n, project_switcher};
    use desktop_assets::assets::Icon;
    use desktop_navigation::components::top_bar::widgets::{
        icon_svg, icon_svg_style, icon_toggle_button_style,
    };
    use desktop_ui_controls::tooltip::tooltip_dark_style;
    use iced::widget::{button, text, tooltip};

    let label = I18n::new(app.general_settings.desktop_locale).__("聊天终端");
    let active = project_switcher::project_terminal_active(app);
    let action = project_switcher::surface_idle(app)
        .then(|| project_switcher::terminal_entry_message(app));
    let enabled = action.is_some();
    let icon = icon_svg(Icon::Terminal).style(move |theme, _| icon_svg_style(theme, enabled));
    let control = button(icon)
        .height(24)
        .padding([4, 6])
        .style(move |theme, status| icon_toggle_button_style(theme, status, enabled, active))
        .on_press_maybe(action);
    tooltip(control, text(label).size(12), tooltip::Position::Top)
        .gap(8)
        .padding(6)
        .style(tooltip_dark_style)
        .into()
}

#[cfg(test)]
#[path = "app_view_status_tests.rs"]
mod app_view_status_tests;
