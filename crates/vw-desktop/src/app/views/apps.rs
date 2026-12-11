//! 应用中心视图组合。弹窗激活时阻断底层标题栏与磁贴交互。

use crate::app::{App, Message};
use iced::Element;

mod modals;
mod tiles;
mod ui;

pub(crate) use tiles::{launcher_tiles, map as tile_message};

pub(crate) fn bookmark_modal_open(app: &App) -> bool {
    (app.web_navigation.show_web_links_menu || app.web_navigation.editing_web_bookmark.is_some())
        && (app.navigation_tabs.screen == crate::app::Screen::Apps
            || crate::app::resource_tabs::main_launcher_active(app))
}

pub(crate) fn with_launcher_modal<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    if app.navigation_tabs.screen != crate::app::Screen::Apps
        && bookmark_modal_open(app)
        && let Some((card, close)) = modals::active_modal(app)
    {
        return desktop_ui_controls::system_settings_common::settings_modal_overlay_with_escape(
            base, close, card,
        );
    }
    base
}

pub fn view(app: &App) -> Element<'_, Message> {
    let active_modal = modals::active_modal(app);
    let blocked = active_modal.is_some();
    desktop_apps_ui::apps_view::view(tiles::render_header(app, blocked), tiles::render_tiles_grid(app, blocked), active_modal)
}

#[cfg(test)]
#[path = "apps_tests.rs"]
mod apps_tests;
