use crate::app::views::project::work_resources;
use crate::app::{App, Message};
use desktop_navigation::components::top_bar::controls as domain;
pub(super) fn settings_button(i18n: crate::app::i18n::I18n) -> iced::Element<'static, Message> {
    domain::settings_button(i18n).map(super::mapping::map_message)
}
pub(super) fn project_view_tools(app: &App) -> iced::Element<'_, Message> {
    domain::project_view_tools(&domain::State {
        screen: app.navigation_tabs.screen,
        workspace_mode: app.navigation_mode.workspace_mode,
        desktop_locale: app.general_settings.desktop_locale,
        show_settings: app.navigation_panels.show_settings,
        workspace_panel_visible: work_resources::panel_visible(
            app,
            app.navigation_mode.workspace_mode,
        ),
        work_sidebar_collapsed: app.navigation_sidebar.work_sidebar_collapsed,
        #[cfg(not(target_arch = "wasm32"))]
        terminal_visible: crate::app::cli_workbench::terminal_dock_visible(app),
        #[cfg(target_arch = "wasm32")]
        terminal_visible: false,
        #[cfg(not(target_arch = "wasm32"))]
        pet_visible: app.task_pet_window_id.is_some(),
        #[cfg(target_arch = "wasm32")]
        pet_visible: false,
    })
    .map(super::mapping::map_message)
}
