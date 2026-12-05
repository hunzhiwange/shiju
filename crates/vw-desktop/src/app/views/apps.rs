//! 应用中心视图组合。弹窗激活时阻断底层标题栏与磁贴交互。

use crate::app::{App, Message};
use iced::Element;

mod modals;
mod tiles;
mod ui;

pub fn view(app: &App) -> Element<'_, Message> {
    let active_modal = modals::active_modal(app);
    let blocked = active_modal.is_some();
    desktop_apps_ui::apps_view::view(tiles::render_header(app, blocked), tiles::render_tiles_grid(app, blocked), active_modal)
}

#[cfg(test)]
#[path = "apps_tests.rs"]
mod apps_tests;
