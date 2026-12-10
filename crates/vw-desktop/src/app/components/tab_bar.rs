//! 标签栏的桌面消息适配。
use std::borrow::Cow;

pub use desktop_navigation::components::tab_bar::TAB_BAR_HEIGHT;
use desktop_assets::assets::Icon;
use desktop_editor::components::preview_panel::styles::file_icon_for;
use desktop_navigation::panel::tabs::{EDITOR_TAB_ID, parse_work_resource_tab_id};

use crate::app::message::view::MenuType;
use crate::app::{App, Message, resource_tabs};

pub fn view(app: &App) -> iced::Element<'_, Message> {
    let mut open_tabs = Cow::Borrowed(app.navigation_tabs.open_tabs.as_slice());
    let mut file_icons = Vec::new();
    for (index, tab) in app.navigation_tabs.open_tabs.iter().enumerate() {
        if let Some(id) = parse_work_resource_tab_id(&tab.id) {
            open_tabs.to_mut()[index].title = resource_tabs::title(app, id);
            if let Some(path) = resource_tabs::file_path(app, id) {
                file_icons.push((tab.id.as_str(), file_icon_for(path)));
            }
        } else if tab.id == EDITOR_TAB_ID {
            let icon = app.navigation_tabs.standalone_preview_document()
                .map_or(Icon::Document, |document| file_icon_for(&document.title));
            file_icons.push((tab.id.as_str(), icon));
        }
    }
    desktop_navigation::components::tab_bar::view(&desktop_navigation::components::tab_bar::State {
        open_tabs: &open_tabs,
        file_icons: &file_icons,
        active_tab_id: &app.navigation_tabs.active_tab_id,
        hovered_tab_id: &app.navigation_tabs.hovered_tab_id,
        screen: app.navigation_tabs.screen,
        desktop_locale: app.general_settings.desktop_locale,
        overflow_open: app.navigation_panels.active_menu == Some(MenuType::TabOverflow),
        context_menu: app.navigation_panels.tab_context_menu.as_ref(),
    })
    .map(super::top_bar::mapping::map_message)
}
