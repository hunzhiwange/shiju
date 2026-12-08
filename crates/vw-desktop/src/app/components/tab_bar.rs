//! 标签栏的桌面消息适配。
use std::borrow::Cow;

pub use desktop_navigation::components::tab_bar::TAB_BAR_HEIGHT;
use desktop_navigation::panel::tabs::parse_work_resource_tab_id;

use crate::app::message::view::MenuType;
use crate::app::{App, Message, resource_tabs};

pub fn view(app: &App) -> iced::Element<'_, Message> {
    let mut open_tabs = Cow::Borrowed(app.navigation_tabs.open_tabs.as_slice());
    if open_tabs.iter().any(|tab| parse_work_resource_tab_id(&tab.id).is_some()) {
        for tab in open_tabs.to_mut() {
            if let Some(id) = parse_work_resource_tab_id(&tab.id) {
                tab.title = resource_tabs::title(app, id);
            }
        }
    }
    desktop_navigation::components::tab_bar::view(&desktop_navigation::components::tab_bar::State {
        open_tabs: &open_tabs,
        active_tab_id: &app.navigation_tabs.active_tab_id,
        hovered_tab_id: &app.navigation_tabs.hovered_tab_id,
        screen: app.navigation_tabs.screen,
        desktop_locale: app.general_settings.desktop_locale,
        overflow_open: app.navigation_panels.active_menu == Some(MenuType::TabOverflow),
        context_menu: app.navigation_panels.tab_context_menu.as_ref(),
    })
    .map(super::top_bar::mapping::map_message)
}
