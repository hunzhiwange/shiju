use crate::app::{App, Message};
use iced::Element;

mod modals;
mod tiles;
mod ui;

pub(crate) use tiles::{launcher_tiles, map as tile_message};

pub(crate) fn bookmark_modal_open(app: &App) -> bool {
    (app.web_navigation.show_web_links_menu || app.web_navigation.editing_web_bookmark.is_some())
        && crate::app::resource_tabs::active_launcher(app).is_some()
}

pub(crate) fn with_launcher_modal<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    if bookmark_modal_open(app)
        && let Some((card, close)) = modals::active_modal(app)
    {
        return desktop_ui_controls::system_settings_common::settings_modal_overlay_with_escape(
            base, close, card,
        );
    }
    base
}

#[cfg(test)]
#[path = "apps_tests.rs"]
mod apps_tests;
